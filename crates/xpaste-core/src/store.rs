//! SQLite 存储：建库、迁移、键值与设置持久化，记录读写、去重与清理。

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params};
use serde_json::Value;

use crate::{
    AppSummary, CoreError, ExportedSnippet, FileEntry, Flavor, ImageInfo, Kind, NewMeme, NewRecord,
    PinyinMode, QrCode, RecordDetail, RecordSummary, SearchHit, SearchOptions, Settings, Snapshot,
    SnippetMeta, VideoInfo, capture, detect, ocr_state, pinyin, snippet_keyword, snippet_name,
    text_flavor,
};

/// 按版本排列的迁移脚本；第 i 项把 `user_version` 从 i 升到 i+1。
const MIGRATIONS: &[&str] = &[
    r"
CREATE TABLE apps (id TEXT PRIMARY KEY, name TEXT NOT NULL, icon_path TEXT);
CREATE TABLE records (
  id INTEGER PRIMARY KEY AUTOINCREMENT, hash BLOB NOT NULL UNIQUE, kind TEXT NOT NULL, title TEXT NOT NULL,
  text TEXT, paths TEXT, link_title TEXT, lang TEXT, size INTEGER NOT NULL, meta TEXT,
  search_text TEXT NOT NULL, app_id TEXT REFERENCES apps(id), copied_at INTEGER NOT NULL,
  uses INTEGER NOT NULL DEFAULT 0, pinned INTEGER NOT NULL DEFAULT 0, deleted_at INTEGER);
CREATE INDEX records_copied_at ON records(copied_at);
CREATE TABLE flavors (
  record_id INTEGER NOT NULL REFERENCES records(id) ON DELETE CASCADE,
  item INTEGER NOT NULL CHECK (item < 65536), format TEXT NOT NULL, data BLOB, file TEXT,
  PRIMARY KEY (record_id, item, format));
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
",
    // 阶段 9：删去颜色类型，已有颜色记录按文本处理。颜色文本是单行 HEX，去掉首尾空白（含制表、换行）即文本标题规则
    "UPDATE records SET kind = 'text', title = trim(text, ' ' || char(9, 10, 13)) WHERE kind = 'color';",
    // 阶段 9.1：标题进搜索文本（位图截图的自动标题此前搜不到）
    "UPDATE records SET search_text = search_text || char(10) || lower(title) WHERE title <> '' AND instr(search_text, lower(title)) = 0;",
    // 阶段 10：图片文字识别。已有图片默认 0（待识别）进回填队列；非图片的 0 不被消费
    "ALTER TABLE records ADD COLUMN ocr_text TEXT;
ALTER TABLE records ADD COLUMN ocr_state INTEGER NOT NULL DEFAULT 0;",
    // 搜索索引：search_text 的 trigram 全文索引（外部内容表，不复制正文），三个触发器保持同步，
    // 建表时按已有记录重建一次。≥ 3 个字符的查询走 MATCH，更短的仍用 instr 扫描（见 search_sql）
    r"
CREATE VIRTUAL TABLE fts USING fts5(search_text, content='records', content_rowid='id', tokenize='trigram');
CREATE TRIGGER records_fts_ai AFTER INSERT ON records BEGIN
  INSERT INTO fts(rowid, search_text) VALUES (new.id, new.search_text);
END;
CREATE TRIGGER records_fts_ad AFTER DELETE ON records BEGIN
  INSERT INTO fts(fts, rowid, search_text) VALUES ('delete', old.id, old.search_text);
END;
CREATE TRIGGER records_fts_au AFTER UPDATE OF search_text ON records BEGIN
  INSERT INTO fts(fts, rowid, search_text) VALUES ('delete', old.id, old.search_text);
  INSERT INTO fts(rowid, search_text) VALUES (new.id, new.search_text);
END;
INSERT INTO fts(fts) VALUES ('rebuild');
",
    // 拼音搜索：py_text 存 search_text 的拼音索引行（'' 没有汉字），fts_py 是它区分大小写的 trigram 索引
    // （首字母行大写、全拼音节前带 '，见 pinyin::index_text），触发器同步；先 rebuild 把已有行按 NULL 登记，
    // 之后补建（migrate 在同一个事务里调用 backfill_pinyin）更新时触发器的 'delete' 才对得上索引条目
    r"
ALTER TABLE records ADD COLUMN py_text TEXT;
CREATE VIRTUAL TABLE fts_py USING fts5(py_text, content='records', content_rowid='id', tokenize='trigram case_sensitive 1');
CREATE TRIGGER records_fts_py_ai AFTER INSERT ON records BEGIN
  INSERT INTO fts_py(rowid, py_text) VALUES (new.id, new.py_text);
END;
CREATE TRIGGER records_fts_py_ad AFTER DELETE ON records BEGIN
  INSERT INTO fts_py(fts_py, rowid, py_text) VALUES ('delete', old.id, old.py_text);
END;
CREATE TRIGGER records_fts_py_au AFTER UPDATE OF py_text ON records BEGIN
  INSERT INTO fts_py(fts_py, rowid, py_text) VALUES ('delete', old.id, old.py_text);
  INSERT INTO fts_py(rowid, py_text) VALUES (new.id, new.py_text);
END;
INSERT INTO fts_py(fts_py) VALUES ('rebuild');
",
    // 阶段 14 片段：snippet_body 不为 NULL 即片段，库里按置顶存（旧版本也跳过置顶，不会清掉它），M25 规则 10
    "ALTER TABLE records ADD COLUMN snippet_body TEXT;",
    // 阶段 15 翻译：每条记录只存最新一份译文，见 M26 规则 12
    "ALTER TABLE records ADD COLUMN translation TEXT;\nALTER TABLE records ADD COLUMN translation_lang TEXT;",
    // 阶段 15.1 译文标注翻译方式（`system` / `openai:{模型}`），M26 规则 12、16
    "ALTER TABLE records ADD COLUMN translation_engine TEXT;",
    // 表情包库：meme 不为 NULL 即表情包（JSON：info 与做法 scene），库里按置顶存、豁免所有清理
    "ALTER TABLE records ADD COLUMN meme TEXT;",
    // M22：图片里识别出的二维码，JSON 数组；NULL = 没识别过或没有码
    "ALTER TABLE records ADD COLUMN qr TEXT;",
    // M25 规则 12、14：片段关键词与是否允许自动展开
    "ALTER TABLE records ADD COLUMN snippet_keyword TEXT; ALTER TABLE records ADD COLUMN snippet_auto INTEGER NOT NULL DEFAULT 0;",
    // M22 规则 7、16：v0.1.92 上线识别失效兜底，之前因本进程识别失效而失败（3）的图片一次性改为已跳过（4）：
    // 开着补识别时会被重新识别；关着时仍显示“重新识别”，文件记录的改字、做表情包入口也照旧（待识别 0 会被前端当作不含图片）
    "UPDATE records SET ocr_state = 4 WHERE ocr_state = 3;",
    // 只为新采集的文件内容和表情包保存无法从普通字段还原的原文，不回读历史文件。
    "ALTER TABLE records ADD COLUMN search_original TEXT;",
    "ALTER TABLE records ADD COLUMN translation_source TEXT;",
    // 沿用 pinned 标记手动加入常用的历史，保留旧记录和降级时的清理保护。
    // 手动移出后不再自动收录，也不修改真实使用次数。
    "ALTER TABLE records ADD COLUMN favorite_excluded INTEGER NOT NULL DEFAULT 0;",
];

const SUBDIRS: [&str; 5] = ["blobs", "images", "thumbs", "icons", "memes"];

/// 超过此大小的 flavor 数据写到 `blobs/<id>/<n>`。
const INLINE_MAX: usize = 1_048_576;
/// 详情返回的正文上限（字节）。
const DETAIL_TEXT_MAX: usize = 200 * 1024;
const DAY_MS: i64 = 86_400_000;

/// 片段在两层上豁免所有清理（M25 规则 10）：库里按置顶存（`pinned = 1`），
/// 这里再显式排除 `snippet_body IS NOT NULL`。后者是纵深防御：用户降级后在旧版本里
/// 取消“置顶历史行”，再升级回来，片段也绝不能被清掉。表情包同理（`meme IS NULL`）。
const CLEARABLE_HISTORY: &str =
    "pinned = 0 AND snippet_body IS NULL AND meme IS NULL AND deleted_at IS NULL";

/// `save_snippet` 的结果：后两项告诉调用方要不要给新 id 补投后台任务。
#[derive(Debug)]
pub struct SavedSnippet {
    pub id: i64,
    pub needs_thumb: bool,
    pub needs_ocr: bool,
}

const SUMMARY_SQL: &str = "SELECT r.id, r.kind, r.title, a.name, a.icon_path, r.copied_at, r.uses,
  CASE WHEN r.pinned = 1 THEN 1 WHEN r.favorite_excluded = 1 THEN 0 END,
  r.size, r.lang, r.meta, r.ocr_state, r.snippet_body,
  CASE WHEN r.kind IN ('text', 'code') THEN length(rtrim(r.text, char(9, 10, 13, 32)))
    - length(replace(rtrim(r.text, char(9, 10, 13, 32)), char(10), '')) + 1 END,
  CASE WHEN r.kind = 'link' THEN substr(r.text, 1, 2048) END,
  CASE WHEN r.kind = 'file' AND json_valid(r.paths) THEN json_array_length(r.paths) END,
  r.meme,
  CASE WHEN json_valid(r.qr) THEN json_array_length(r.qr) ELSE 0 END,
  r.snippet_keyword, r.snippet_auto
  FROM records r LEFT JOIN apps a ON a.id = r.app_id";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upsert {
    Added(i64),
    Merged(i64),
}

/// 存着的译文（`Store::stored_translation`）：升级前存的没有语言与翻译方式（库迁移 8、9）。
#[derive(Clone, PartialEq)]
pub struct StoredTranslation {
    pub source: Option<String>,
    pub text: String,
    pub lang: Option<String>,
    pub engine: Option<String>,
}

/// 译文是剪切板内容的翻译，调试输出只给字数。
impl std::fmt::Debug for StoredTranslation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredTranslation")
            .field("text_chars", &self.text.chars().count())
            .field("lang", &self.lang)
            .field("engine", &self.engine)
            .finish()
    }
}

pub struct Store {
    conn: Connection,
    pub dir: PathBuf,
}

impl Store {
    /// 打开 `dir/xpaste.db`（不存在则创建），并建好附属目录。
    pub fn open(dir: &Path) -> Result<Store, CoreError> {
        make_dirs(dir)?;
        Self::init(Connection::open(dir.join("xpaste.db"))?, dir)
    }

    /// 测试用：内存数据库，文件仍放在 `dir` 下。
    pub fn open_in_memory(dir: &Path) -> Result<Store, CoreError> {
        make_dirs(dir)?;
        Self::init(Connection::open_in_memory()?, dir)
    }

    fn init(mut conn: Connection, dir: &Path) -> Result<Store, CoreError> {
        // 内存库返回 "memory"，无害
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&mut conn)?;
        Ok(Store {
            conn,
            dir: dir.to_path_buf(),
        })
    }

    pub fn schema_version(&self) -> Result<u32, CoreError> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn kv_get(&self, key: &str) -> Result<Option<String>, CoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn kv_set(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO kv(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// 缺失或整段损坏时回落到默认设置；个别项读不出或不合法时只回落那几项（`Settings::from_json_lenient`）。
    pub fn load_settings(&self) -> Settings {
        match self.kv_get("settings") {
            Ok(Some(raw)) => match Settings::from_json_lenient(&raw) {
                Ok((s, dropped)) => {
                    if !dropped.is_empty() {
                        log::warn!(
                            "已保存的设置有 {} 项读不出或不合法，这几项用默认值：{}",
                            dropped.len(),
                            dropped.join(", ")
                        );
                    }
                    s
                }
                Err(e) => {
                    log::warn!("设置解析失败，使用默认值：{e}");
                    Settings::default()
                }
            },
            Ok(None) if matches!(self.kv_get("localeDefaults"), Ok(None)) => {
                Settings::from_json_lenient("{}")
                    .expect("空对象可解析为旧设置")
                    .0
            }
            Ok(None) => Settings::default(),
            Err(e) => {
                log::warn!("读取设置失败，使用默认值：{e}");
                Settings::default()
            }
        }
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), CoreError> {
        if !s.expansion_match_case {
            let mut keys = std::collections::BTreeMap::<String, Vec<String>>::new();
            for (_, key) in self.auto_snippets()? {
                keys.entry(key.to_ascii_lowercase()).or_default().push(key);
            }
            let conflicts: Vec<_> = keys
                .into_values()
                .filter(|v| v.len() > 1)
                .flatten()
                .collect();
            if !conflicts.is_empty() {
                return Err(CoreError::InvalidSettings(format!(
                    "自动展开关键词冲突：{}",
                    conflicts.join("、")
                )));
            }
        }
        self.kv_set("settings", &serde_json::to_string(s)?)
    }

    /// 按 hash 去重入库；新增时按 `max_records` 从可清理的历史中删去最旧记录，返回被删 id。
    pub fn insert_or_merge(
        &mut self,
        r: &NewRecord,
        now_ms: i64,
        max_records: u32,
    ) -> Result<(Upsert, Vec<i64>), CoreError> {
        let tx = self.conn.transaction()?;
        let hit: Option<i64> = tx
            .query_row(
                "SELECT id FROM records WHERE hash = ?1",
                [&r.hash[..]],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = hit {
            tx.execute(
                "UPDATE records SET uses = uses + 1, deleted_at = NULL,
                   copied_at = ?1 WHERE id = ?2",
                params![now_ms, id],
            )?;
            // 只使用本次授权采集到的正文。保留历史记录的来源、标题、识别文字和二维码。
            if let (Kind::File, Some(original)) = (r.kind, &r.search_original) {
                let changed = tx.execute(
                    "UPDATE records SET search_original=?1 WHERE id=?2 AND kind='file' AND search_original IS NOT ?1",
                    params![original, id],
                )?;
                if changed != 0 {
                    reindex_record(&tx, id)?;
                }
            }
            tx.commit()?;
            return Ok((Upsert::Merged(id), Vec::new()));
        }

        if let Some(app) = &r.app {
            tx.execute(
                "INSERT INTO apps(id, name) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name",
                [&app.id, &app.name],
            )?;
        }
        let paths = if r.paths.is_empty() {
            None
        } else {
            let v: Vec<String> = r.paths.iter().map(|p| p.display().to_string()).collect();
            Some(serde_json::to_string(&v)?)
        };
        let meta = r.meta.as_ref().map(serde_json::to_string).transpose()?;
        tx.execute(
            "INSERT INTO records(hash, kind, title, text, paths, link_title, lang, size, meta,
               search_text, app_id, copied_at, py_text,search_original) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                &r.hash[..],
                r.kind.as_str(),
                r.title,
                r.text,
                paths,
                r.link_title,
                r.lang,
                r.size as i64,
                meta,
                r.search_text,
                r.app.as_ref().map(|a| &a.id),
                now_ms,
                pinyin::index_text(&r.search_text),r.search_original
            ],
        )?;
        let id = tx.last_insert_rowid();

        let mut writes: Vec<(PathBuf, &[u8])> = Vec::new();
        for (n, f) in r.flavors.iter().enumerate() {
            let (data, file) = if f.data.len() <= INLINE_MAX {
                (Some(&f.data[..]), None)
            } else {
                let rel = format!("blobs/{id}/{n}");
                writes.push((self.dir.join(&rel), &f.data));
                (None, Some(rel))
            };
            tx.execute(
                "INSERT INTO flavors(record_id, item, format, data, file) VALUES (?1,?2,?3,?4,?5)",
                params![id, i64::from(f.item), f.format, data, file],
            )?;
        }
        if let Some(b) = &r.bitmap {
            writes.push((self.dir.join("images").join(format!("{id}.png")), b));
        }

        let removed = ids_in(
            &tx,
            &format!(
                "SELECT id FROM records WHERE {CLEARABLE_HISTORY}
                 ORDER BY copied_at DESC, id DESC LIMIT -1 OFFSET ?1"
            ),
            &[&max_records],
        )?;
        delete_rows(&tx, &removed)?;

        // 文件最后写，失败时回滚事务并清掉已写的文件
        let written = write_all(&writes).and_then(|()| tx.commit().map_err(CoreError::from));
        if let Err(e) = written {
            self.delete_files(id);
            return Err(e);
        }
        for &rid in &removed {
            self.delete_files(rid);
        }
        Ok((Upsert::Added(id), removed))
    }

    pub fn list_summaries(&self) -> Result<Vec<RecordSummary>, CoreError> {
        let sql = format!(
            "{SUMMARY_SQL} WHERE r.deleted_at IS NULL ORDER BY r.copied_at DESC, r.id DESC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| self.summary_row(row))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 不区分是否已软删除。
    pub fn summary(&self, id: i64) -> Result<Option<RecordSummary>, CoreError> {
        Ok(self
            .conn
            .query_row(&format!("{SUMMARY_SQL} WHERE r.id = ?1"), [id], |row| {
                self.summary_row(row)
            })
            .optional()?)
    }

    /// 未软删除的记录摘要；已删除或不存在时为 None（发给前端前用它，避免已删记录复现）。
    pub fn live_summary(&self, id: i64) -> Result<Option<RecordSummary>, CoreError> {
        Ok(self
            .conn
            .query_row(
                &format!("{SUMMARY_SQL} WHERE r.id = ?1 AND r.deleted_at IS NULL"),
                [id],
                |row| self.summary_row(row),
            )
            .optional()?)
    }

    pub fn detail(&self, id: i64) -> Result<Option<RecordDetail>, CoreError> {
        let Some(summary) = self.summary(id)? else {
            return Ok(None);
        };
        let (text, link_title, paths, meta, ocr_text, translation, translation_lang, translation_engine, qr, translation_source): (
            Option<String>,
            _,
            Option<String>,
            Option<String>,
            _,
            _,
            _,
            _,
            Option<String>,
            _,
        ) = self.conn.query_row(
            "SELECT text, link_title, paths, meta, ocr_text, translation, translation_lang, translation_engine, qr, translation_source FROM records WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                ))
            },
        )?;
        let meta = parse_meta(meta);
        let (text, truncated) = match text {
            Some(mut t) if t.len() > DETAIL_TEXT_MAX => {
                let mut end = DETAIL_TEXT_MAX;
                while !t.is_char_boundary(end) {
                    end -= 1;
                }
                t.truncate(end);
                (Some(t), true)
            }
            t => (t, false),
        };
        let paths: Vec<String> = if summary.meme.is_some() {
            // 表情包按当前数据目录找文件，不认存下的路径
            let meme: Option<String> =
                self.conn
                    .query_row("SELECT meme FROM records WHERE id = ?1", [id], |r| r.get(0))?;
            meme.and_then(|m| meme_path(&self.dir, &m, paths.as_deref()))
                .map(|p| p.display().to_string())
                .into_iter()
                .collect()
        } else {
            match paths {
                Some(p) => serde_json::from_str(&p)?,
                None => Vec::new(),
            }
        };
        let files: Vec<FileEntry> = paths
            .into_iter()
            .map(|path| {
                let p = Path::new(&path);
                FileEntry {
                    name: p
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                    ext: p
                        .extension()
                        .map_or_else(String::new, |e| e.to_string_lossy().to_lowercase()),
                    size: std::fs::metadata(p).map_or(0, |m| m.len()),
                    exists: p.exists(),
                    path,
                }
            })
            .collect();
        let dim = |k: &str| {
            meta.as_ref()
                .and_then(|m| m.get(k)?.as_u64())
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0)
        };
        let image =
            existing(self.dir.join("images").join(format!("{id}.png"))).map(|src| ImageInfo {
                src,
                w: dim("w"),
                h: dim("h"),
            });
        let video = match files.first() {
            Some(f) if summary.kind == Kind::Video => Some(VideoInfo {
                src: f.exists.then(|| f.path.clone()),
                w: dim("w"),
                h: dim("h"),
                fps: meta
                    .as_ref()
                    .and_then(|m| m.get("fps")?.as_f64())
                    .unwrap_or(0.0),
                codec: meta
                    .as_ref()
                    .and_then(|m| m.get("codec")?.as_str())
                    .unwrap_or_default()
                    .to_owned(),
            }),
            _ => None,
        };
        Ok(Some(RecordDetail {
            summary,
            text,
            truncated,
            link_title,
            files,
            image,
            video,
            ocr_text,
            translation,
            translation_lang,
            translation_engine,
            translation_source,
            // 解析失败按没有码处理
            qr: qr
                .and_then(|j| serde_json::from_str(&j).ok())
                .unwrap_or_default(),
        }))
    }

    /// 写最新一份译文（M26 规则 12）；只写未删除的记录，返回是否写入。
    pub fn set_translation(
        &self,
        id: i64,
        text: &str,
        lang: &str,
        engine: &str,
    ) -> Result<bool, CoreError> {
        self.set_translation_pair(id, text, lang, engine, None)
    }

    pub fn set_translation_pair(
        &self,
        id: i64,
        text: &str,
        lang: &str,
        engine: &str,
        source: Option<&str>,
    ) -> Result<bool, CoreError> {
        let n = self.conn.execute(
            "UPDATE records SET translation = ?1, translation_lang = ?2, translation_engine = ?4, translation_source = ?5 WHERE id = ?3 AND deleted_at IS NULL",
            params![text, lang, id, engine, source],
        )?;
        Ok(n > 0)
    }

    /// 存着的译文与它的语言、翻译方式（M26 规则 4、12、16）；没有译文、已删除、不存在为 None。
    /// 翻译入口只要这四列，不跑整条记录的 `detail`。
    pub fn stored_translation(&self, id: i64) -> Result<Option<StoredTranslation>, CoreError> {
        Ok(self.conn.query_row(
            "SELECT translation, translation_lang, translation_engine, translation_source FROM records WHERE id = ?1 AND deleted_at IS NULL AND translation IS NOT NULL",
            [id],
            |r| Ok(StoredTranslation {
                text:r.get(0)?,
                lang:r.get(1)?,
                engine:r.get(2)?,
                source:r.get(3)?,
            }),
        ).optional()?)
    }

    /// 可翻译的原文（M26 规则 1）：文本、代码取全文，图片、文件在识别出文字时取识别结果；其余、已删除、不存在为 None。
    pub fn translate_source(&self, id: i64) -> Result<Option<String>, CoreError> {
        let row: Option<(String, Option<String>, Option<String>, u8)> = self
            .conn
            .query_row(
                "SELECT kind, text, ocr_text, ocr_state FROM records WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        Ok(
            row.and_then(|(kind, text, ocr, state)| match Kind::parse(&kind)? {
                Kind::Text | Kind::Code => text,
                Kind::Image | Kind::File if state == ocr_state::TEXT => ocr,
                _ => None,
            }),
        )
    }

    /// 读回原始 flavor 数据（大块从 blobs 读）。
    pub fn flavors(&self, id: i64) -> Result<Vec<Flavor>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT item, format, data, file FROM flavors WHERE record_id = ?1
             ORDER BY rowid",
        )?;
        let rows = stmt
            .query_map([id], |row| {
                Ok((
                    row.get::<_, u32>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<Vec<u8>>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(item, format, data, file)| {
                let data = match (data, file) {
                    (_, Some(f)) => std::fs::read(self.dir.join(f))?,
                    (d, None) => d.unwrap_or_default(),
                };
                Ok(Flavor { item, format, data })
            })
            .collect()
    }

    /// 默认搜索保留旧入口与时间顺序，调用方在各自的分组内使用 rank。
    pub fn search_hits(&self, q: &str) -> Result<Vec<SearchHit>, CoreError> {
        self.search_with_options(q, SearchOptions::default())
    }

    pub fn search_with_options(
        &self,
        query: &str,
        opts: SearchOptions,
    ) -> Result<Vec<SearchHit>, CoreError> {
        let lower = query.to_lowercase();
        let needle = opts.normalize(query);
        let py = opts.pinyin != PinyinMode::Off
            && lower.len() <= pinyin::MAX_QUERY
            && pinyin::is_pinyin_query(&lower);
        let initials = py && lower.len() == 2;
        // 原有 trigram 索引没有折叠重音。只有显式要求折叠拉丁字母时才放宽候选。
        let fold = opts.fold_accents && needle.chars().any(is_latin);
        let (clause, args) = if fold {
            ("1", vec![])
        } else {
            search_sql(&lower, py)
        };
        // 两字母查询不为拼音候选读取大字段。常规查询只读小写索引，区分大小写才取各原始字段。
        let literal = if initials && !fold {
            "instr(search_text, :q) > 0"
        } else {
            "1"
        };
        let original = if opts.match_case {
            ",text,link_title,paths,(SELECT name FROM apps WHERE apps.id=records.app_id),search_original"
        } else {
            ""
        };
        // 默认全文模式已经由两种 FTS 的并集筛出，字面未命中就只可能是拼音。
        // 只有放宽候选或按原文过滤时才需要再次核对拼音索引。
        let check_py = py && !initials && (fold || opts.match_case);
        let py_text = if check_py { "py_text" } else { "NULL" };
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT id,title,CASE WHEN {literal} THEN search_text END,
                    ocr_text,qr,
                    snippet_keyword,{py_text}{original}
             FROM records WHERE deleted_at IS NULL AND {clause} ORDER BY copied_at DESC, id DESC"
        ))?;
        if let Some(i) = stmt.parameter_index(":q")? {
            stmt.raw_bind_parameter(i, &lower)?;
        }
        for (k, v) in args {
            let i = stmt.parameter_index(k)?.unwrap();
            stmt.raw_bind_parameter(i, v)?;
        }
        let mut rows = stmt.raw_query();
        let mut hits = vec![];
        while let Some(r) = rows.next()? {
            let title = opt_str(r, 1)?.unwrap_or_default();
            let literal = opt_str(r, 2)?;
            let mut hit = SearchHit {
                id: r.get(0)?,
                rank: 3,
                snippet: None,
                mark: None,
                qr: false,
            };
            if needle.is_empty() {
                hit.rank = 0;
            } else if let Some(index) = literal {
                let mut rank =
                    |s: &str| hit.rank = hit.rank.min(field_rank(&opts.normalize(s), &needle));
                if !opts.match_case {
                    hit.rank = if fold && !index.is_ascii() {
                        field_rank(&fold_latin(index), &needle)
                    } else {
                        field_rank(index, &needle)
                    };
                } else {
                    rank(title);
                    for i in [7, 8, 10, 11] {
                        if let Some(t) = opt_str(r, i)? {
                            rank(t);
                        }
                    }
                    if let Some(paths) = opt_str(r, 9)? {
                        for p in serde_json::from_str::<Vec<PathBuf>>(paths).unwrap_or_default() {
                            rank(&p.to_string_lossy());
                            if let Some(name) = p.file_name() {
                                rank(&name.to_string_lossy());
                            }
                        }
                    }
                }
                if let Some(k) = opt_str(r, 5)? {
                    hit.rank = hit
                        .rank
                        .min(field_rank(&opts.normalize(k), &needle))
                        .min(field_rank(&opts.normalize(title), &needle));
                }
                if hit.rank == 3 && !py && !opts.match_case {
                    continue;
                }
                let title_match = || opts.normalize(title).contains(&needle);
                if let Some(t) = opt_str(r, 3)? {
                    let rank = field_rank(&opts.normalize(t), &needle);
                    hit.rank = hit.rank.min(rank);
                    if rank < 3 && !title_match() {
                        hit.snippet = snippet(t, &needle, opts);
                    }
                }
                if let Some(json) = opt_str(r, 4)? {
                    for c in serde_json::from_str::<Vec<QrCode>>(json).unwrap_or_default() {
                        let rank = field_rank(&opts.normalize(&c.text), &needle);
                        hit.rank = hit.rank.min(rank);
                        if hit.snippet.is_none() && rank < 3 && !title_match() {
                            hit.snippet = snippet(&c.text, &needle, opts);
                            hit.qr = true;
                        }
                    }
                }
            }
            if hit.rank == 3 {
                if initials {
                    if title.is_ascii() {
                        continue;
                    }
                    let Some(m) = pinyin::find_initials(title, &lower) else {
                        continue;
                    };
                    hit.mark = Some(m);
                } else if py
                    && (!check_py
                        || opt_str(r, 6)?.is_some_and(|t| pinyin::index_matches(t, &lower)))
                {
                    if pinyin::index_matches(&pinyin::index_text(title), &lower) {
                        hit.mark = pinyin::find(title, &lower);
                    } else if let Some(t) = opt_str(r, 3)?
                        .filter(|t| pinyin::index_matches(&pinyin::index_text(t), &lower))
                    {
                        hit.mark = pinyin::find(t, &lower);
                        hit.snippet = hit.mark.as_deref().and_then(|m| snippet(t, m, opts));
                    }
                } else {
                    continue;
                }
            }
            hits.push(hit);
        }
        Ok(hits)
    }

    /// 写识别结果；只有 `TEXT` 保存原文并把小写文本追加进 `search_text`。返回是否更新了未删除的记录。
    pub fn set_ocr(&self, id: i64, state: u8, text: Option<&str>) -> Result<bool, CoreError> {
        Ok(self.set_ocr_result(id, state, text)?.is_some())
    }

    /// None 表示无法写入，Some(false) 表示识别原文未变，可继续使用在途翻译。
    pub fn set_ocr_result(
        &self,
        id: i64,
        state: u8,
        text: Option<&str>,
    ) -> Result<Option<bool>, CoreError> {
        let text = text.filter(|_| state == ocr_state::TEXT);
        // 首次写入直接追加，不必取回可能很长的文件搜索文本。
        let py = text.map(pinyin::index_text).filter(|p| !p.is_empty());
        let n = self.conn.execute(
            "UPDATE records SET ocr_state = ?1, ocr_text = ?2,
               search_text = CASE WHEN ?3 IS NULL THEN search_text ELSE search_text || char(10) || ?3 END,
               py_text = CASE WHEN ?5 IS NULL THEN py_text ELSE coalesce(py_text, '') || char(10) || ?5 END,
               translation = CASE WHEN ?1 = 1 THEN NULL ELSE translation END,
               translation_lang = CASE WHEN ?1 = 1 THEN NULL ELSE translation_lang END,
               translation_source = CASE WHEN ?1 = 1 THEN NULL ELSE translation_source END,
               translation_engine = CASE WHEN ?1 = 1 THEN NULL ELSE translation_engine END
             WHERE id = ?4 AND deleted_at IS NULL AND ocr_text IS NULL",
            params![state, text, text.map(str::to_lowercase), id, py],
        )?;
        if n > 0 {
            return Ok(Some(true));
        }
        // 重识别失败或没有文字时保留旧结果。删除的记录也不写。
        let Some(text) = text else {
            return Ok(None);
        };
        let row = self.conn.query_row(
            "SELECT search_text, ocr_text, qr FROM records WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
        ).optional()?;
        let Some((search, old, qr)) = row else {
            return Ok(None);
        };
        // 原文未变时复用索引及完整译文，离线也能查看原有翻译。
        if old == text {
            return Ok(Some(false));
        }
        // 文件正文可能只存在于搜索文本里。保留原前缀，剥离旧 OCR 和二维码后缀（两者可能先后写入）。
        let mut codes = String::new();
        if let Some(qr) = qr {
            for code in serde_json::from_str::<Vec<QrCode>>(&qr)? {
                codes.push('\n');
                codes.push_str(&code.text.to_lowercase());
            }
        }
        let suffix = format!("\n{}", old.to_lowercase());
        let Some(base) = search
            .strip_suffix(&codes)
            .and_then(|s| s.strip_suffix(&suffix))
            .or_else(|| {
                search
                    .strip_suffix(&suffix)
                    .and_then(|s| s.strip_suffix(&codes))
            })
        else {
            return Ok(None);
        };
        let mut index = pinyin::index_text(base);
        if let Some(extra) = py {
            index.push('\n');
            index.push_str(&extra);
        }
        let updated = format!("{base}\n{}{codes}", text.to_lowercase());
        // 只替换刚才读到的版本。单条 UPDATE 同步触发两份 FTS 索引。
        let n = self.conn.execute(
            "UPDATE records SET ocr_state = ?1, ocr_text = ?2, search_text = ?3, py_text = ?4,
               translation = NULL, translation_lang = NULL, translation_engine = NULL, translation_source = NULL
             WHERE id = ?5 AND deleted_at IS NULL AND search_text = ?6 AND ocr_text = ?7",
            params![state, text, updated, index, id, search, old],
        )?;
        Ok((n > 0).then_some(true))
    }

    /// 写识别出的二维码（M22）：按行（y 相差小于两码高度较小者的一半算同一行）、行内按 x 排好存 JSON，
    /// 内容小写后追加进 `search_text`（只在此前没写过时追加）。码为空不改任何列、返回 `false`；也只写未删除的记录。
    pub fn set_qr(&self, id: i64, codes: &[QrCode]) -> Result<bool, CoreError> {
        if codes.is_empty() {
            return Ok(false);
        }
        let mut sorted = codes.to_vec();
        // ponytail: 按 y 排序后与行首比较，行内按 x；密集错位排版里"同一行"是近似，够用
        sorted.sort_by(|a, b| a.y.total_cmp(&b.y));
        let mut rows: Vec<Vec<QrCode>> = vec![];
        for c in sorted {
            match rows.last_mut() {
                Some(row) if (c.y - row[0].y).abs() < c.h.min(row[0].h) / 2.0 => row.push(c),
                _ => rows.push(vec![c]),
            }
        }
        let sorted: Vec<QrCode> = rows
            .into_iter()
            .flat_map(|mut r| {
                r.sort_by(|a, b| a.x.total_cmp(&b.x));
                r
            })
            .collect();
        let text = sorted
            .iter()
            .map(|c| c.text.to_lowercase())
            .collect::<Vec<_>>()
            .join("\n");
        let n = self.conn.execute(
            "UPDATE records SET qr = ?1,
               search_text = CASE WHEN qr IS NULL THEN search_text || char(10) || ?2 ELSE search_text END
             WHERE id = ?3 AND deleted_at IS NULL",
            params![serde_json::to_string(&sorted)?, text, id],
        )?;
        Ok(n > 0)
    }

    /// 把 `ids` 里仍待识别的未删除记录一条语句改成 `state`；返回真正改了的 id（顺序不定）。
    pub fn set_ocr_many(&self, ids: &[i64], state: u8) -> Result<Vec<i64>, CoreError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        // u8 直接拼进 SQL，id 走占位符；队列上限约 5000，低于 SQLite 变量上限 32766
        let marks = vec!["?"; ids.len()].join(",");
        let sql = format!(
            "UPDATE records SET ocr_state = {state}
             WHERE ocr_state = {} AND deleted_at IS NULL AND id IN ({marks}) RETURNING id",
            ocr_state::PENDING
        );
        let args: Vec<&dyn ToSql> = ids.iter().map(|id| id as &dyn ToSql).collect();
        ids_in(&self.conn, &sql, &args)
    }

    /// 库里是否已有这个内容哈希的记录（含软删除的：再次复制时会被合并回来）。
    pub fn has_hash(&self, hash: &[u8; 32]) -> Result<bool, CoreError> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM records WHERE hash = ?1", [&hash[..]], |_| {
                Ok(())
            })
            .optional()?
            .is_some())
    }

    /// 未删除记录的正文全文（详情里的 `text` 超过 200 KB 会截断）；没有正文、已删除或不存在为 None。
    pub fn text(&self, id: i64) -> Result<Option<String>, CoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT text FROM records WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    /// 未删除记录的识别状态；已删除或不存在为 None。
    pub fn ocr_state(&self, id: i64) -> Result<Option<u8>, CoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT ocr_state FROM records WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// 处于 `states` 之一的未删除图片，最近复制的在前。
    pub fn ocr_pending_ids(&self, states: &[u8], limit: usize) -> Result<Vec<i64>, CoreError> {
        if states.is_empty() {
            return Ok(Vec::new());
        }
        // u8 直接拼进 SQL，无注入面
        let list = states
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        ids_in(
            &self.conn,
            &format!(
                "SELECT id FROM records WHERE {} AND deleted_at IS NULL
                 AND ocr_state IN ({list}) ORDER BY copied_at DESC, id DESC LIMIT ?1",
                ocr_eligible_sql()
            ),
            &[&(limit as i64)],
        )
    }

    /// (已处理：待识别以外的状态 1–5, 未删除图片总数)
    pub fn ocr_progress(&self) -> Result<(u32, u32), CoreError> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT COALESCE(SUM(ocr_state BETWEEN 1 AND 5), 0), COUNT(*) FROM records
                 WHERE {} AND deleted_at IS NULL",
                ocr_eligible_sql()
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// 最近复制的那条记录：没有软删除、不是片段、不是表情包；没有时为 None。
    pub fn latest_live_id(&self) -> Result<Option<i64>, CoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM records WHERE deleted_at IS NULL AND snippet_body IS NULL AND meme IS NULL
                 ORDER BY copied_at DESC, id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn is_snippet(&self, id: i64) -> Result<bool, CoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT snippet_body IS NOT NULL FROM records WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    /// 文字类片段的名字、正文与关键词，按创建顺序（导出用，M25 规则 11、12）；图片、文件片段不在其中。
    pub fn text_snippets(&self) -> Result<Vec<ExportedSnippet>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT title, text, snippet_keyword, snippet_auto FROM records
             WHERE snippet_body IS NOT NULL AND deleted_at IS NULL AND text IS NOT NULL AND kind IN ('text', 'code', 'link')
             ORDER BY id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ExportedSnippet {
                    name: r.get(0)?,
                    text: r.get(1)?,
                    keyword: r.get(2)?,
                    auto_expand: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// 所有未删除片段（含图片、文件片段）已占用的关键词，导入时查撞车用（M25 规则 12）。
    pub fn snippet_keywords(&self) -> Result<Vec<String>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT snippet_keyword FROM records
             WHERE snippet_body IS NOT NULL AND deleted_at IS NULL AND snippet_keyword IS NOT NULL",
        )?;
        let rows = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(rows)
    }

    /// 允许自动展开、未删除的片段：`(id, 关键词)`（M25 规则 14）。
    pub fn auto_snippets(&self) -> Result<Vec<(i64, String)>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, snippet_keyword FROM records
             WHERE snippet_body IS NOT NULL AND deleted_at IS NULL AND snippet_auto = 1
               AND snippet_keyword IS NOT NULL ORDER BY id",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// 文字类片段的正文；不是片段、已删除或不是文字类返回 None。
    pub fn snippet_text(&self, id: i64) -> Result<Option<String>, CoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT text FROM records
                 WHERE id = ?1 AND snippet_body IS NOT NULL AND deleted_at IS NULL AND kind IN ('text', 'code', 'link')",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// 片段总数（含图片、文件片段）。
    pub fn count_snippets(&self) -> Result<u32, CoreError> {
        Ok(self.conn.query_row(
            "SELECT count(*) FROM records WHERE snippet_body IS NOT NULL AND deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?)
    }

    /// 新建文字片段（M25 规则 10）：不去重、不挂来源应用、不做容量裁剪，库里按置顶存。
    pub fn create_snippet(
        &mut self,
        name: &str,
        text: &str,
        meta: &SnippetMeta,
        now_ms: i64,
    ) -> Result<i64, CoreError> {
        let name = snippet_name(name)?;
        check_snippet_text(text)?;
        let snap = Snapshot {
            text: Some(text.into()),
            flavors: vec![text_flavor(text)],
            ..Default::default()
        };
        let kind = detect::kind(&snap);
        let r = capture::build_record(snap, kind, now_ms);
        let tx = self.conn.transaction()?;
        let (kw, auto) = check_meta(&tx, None, r.kind.as_str(), meta)?;
        tx.execute(
            "INSERT INTO records(hash, kind, title, text, lang, size, search_text, copied_at, pinned, snippet_body, snippet_keyword, snippet_auto)
             VALUES (randomblob(16), ?1, ?2, ?3, ?4, ?5, '', ?6, 1, ?7, ?8, ?9)",
            params![r.kind.as_str(), name, r.text, r.lang, r.size as i64, now_ms, r.title, kw, auto],
        )?;
        let id = tx.last_insert_rowid();
        let writes = insert_flavors(&tx, &self.dir, id, &r.flavors, "")?;
        reindex_record(&tx, id)?;
        let written = write_all(&writes).and_then(|()| tx.commit().map_err(CoreError::from));
        if let Err(e) = written {
            self.delete_files(id);
            return Err(e);
        }
        Ok(id)
    }

    /// 把一条历史记录存为片段（M25 规则 10）：复制行、flavors 与图片/缩略图/大 blob 文件，之后与源记录互不相干。
    pub fn save_snippet(
        &mut self,
        src: i64,
        name: &str,
        meta: &SnippetMeta,
        now_ms: i64,
    ) -> Result<SavedSnippet, CoreError> {
        let name = snippet_name(name)?;
        let tx = self.conn.transaction()?;
        let (kind, state, eligible): (String, i64, bool) = tx
            .query_row(
                &format!(
                    "SELECT kind, ocr_state, {} FROM records
                     WHERE id = ?1 AND snippet_body IS NULL AND meme IS NULL AND deleted_at IS NULL",
                    ocr_eligible_sql()
                ),
                [src],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| CoreError::InvalidSettings("记录不存在".into()))?;
        let is_image = kind == Kind::Image.as_str();
        let (kw, auto) = check_meta(&tx, None, &kind, meta)?;
        tx.execute(
            "INSERT INTO records(hash, kind, title, text, paths, link_title, lang, size, meta, search_text,
               app_id, copied_at, uses, pinned, ocr_text, ocr_state, qr, snippet_body)
             SELECT randomblob(16), kind, ?2, text, paths, link_title, lang, size, meta, '',
               app_id, ?3, 0, 1, ocr_text, ocr_state, qr, CASE WHEN kind = 'image' THEN '' ELSE title END
             FROM records WHERE id = ?1",
            params![src, name, now_ms],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE records SET snippet_keyword = ?1, snippet_auto = ?2 WHERE id = ?3",
            params![kw, auto, id],
        )?;
        reindex_record(&tx, id)?;
        // flavors：内联数据原样复制，大 blob 的登记路径改指新 id 的目录
        let mut copies: Vec<(PathBuf, PathBuf)> = Vec::new();
        for f in blob_files(&tx, src)? {
            debug_assert!(f.starts_with(&format!("blobs/{src}/")));
            let new = f.replacen(&format!("blobs/{src}/"), &format!("blobs/{id}/"), 1);
            copies.push((self.dir.join(&f), self.dir.join(new)));
        }
        // 一条语句按原顺序复制；大 blob 的登记路径改指新 id 的目录
        tx.execute(
            "INSERT INTO flavors(record_id, item, format, data, file)
             SELECT ?2, item, format, data,
               CASE WHEN file IS NULL THEN NULL ELSE ?4 || substr(file, length(?3) + 1) END
             FROM flavors WHERE record_id = ?1 ORDER BY rowid",
            params![src, id, format!("blobs/{src}/"), format!("blobs/{id}/")],
        )?;
        for sub in ["images", "thumbs"] {
            let from = self.dir.join(sub).join(format!("{src}.png"));
            if from.exists() {
                copies.push((from, self.dir.join(sub).join(format!("{id}.png"))));
            }
        }
        let thumb_missing = !self.dir.join("thumbs").join(format!("{src}.png")).exists();
        let copied = copies.iter().try_for_each(|(from, to)| {
            if let Some(d) = to.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::copy(from, to).map(drop)
        });
        if let Err(e) = copied
            .map_err(CoreError::from)
            .and_then(|()| tx.commit().map_err(CoreError::from))
        {
            self.delete_files(id);
            return Err(e);
        }
        Ok(SavedSnippet {
            id,
            needs_thumb: (is_image || kind == Kind::Video.as_str()) && thumb_missing,
            needs_ocr: eligible && state == i64::from(ocr_state::PENDING),
        })
    }

    /// 改片段的名字，`text` 为 Some 时同时改内容（只限文字类，M25 规则 10）。`uses`、`copied_at` 不变。
    pub fn update_snippet(
        &mut self,
        id: i64,
        name: &str,
        text: Option<&str>,
        meta: &SnippetMeta,
    ) -> Result<(), CoreError> {
        let name = snippet_name(name)?;
        if !self.is_snippet(id)? {
            return Err(CoreError::InvalidSettings("不是片段".into()));
        }
        let mut writes = Vec::new();
        let mut old_files: Vec<String> = Vec::new();
        let tx = self.conn.transaction()?;
        let new = match text {
            None => None,
            Some(t) => {
                let kind: String =
                    tx.query_row("SELECT kind FROM records WHERE id = ?1", [id], |r| r.get(0))?;
                if matches!(
                    Kind::parse(&kind),
                    Some(Kind::Image | Kind::Video | Kind::File)
                ) {
                    return Err(CoreError::InvalidSettings("只能修改文字片段的内容".into()));
                }
                check_snippet_text(t)?;
                let snap = Snapshot {
                    text: Some(t.into()),
                    flavors: vec![text_flavor(t)],
                    ..Default::default()
                };
                let kind = detect::kind(&snap);
                Some(capture::build_record(snap, kind, 0))
            }
        };
        let kind = match &new {
            Some(r) => r.kind.as_str().to_string(),
            None => tx.query_row("SELECT kind FROM records WHERE id = ?1", [id], |r| r.get(0))?,
        };
        let (kw, auto) = check_meta(&tx, Some(id), &kind, meta)?;
        tx.execute(
            "UPDATE records SET title = ?1, snippet_keyword = ?2, snippet_auto = ?3 WHERE id = ?4",
            params![name, kw, auto, id],
        )?;
        if let Some(r) = &new {
            tx.execute(
                "UPDATE records SET kind = ?1, text = ?2, lang = ?3, size = ?4, snippet_body = ?5,
                   link_title = NULL, translation = NULL, translation_lang = NULL, translation_engine = NULL, translation_source = NULL WHERE id = ?6",
                params![r.kind.as_str(), r.text, r.lang, r.size as i64, r.title, id],
            )?;
            old_files = blob_files(&tx, id)?;
            tx.execute("DELETE FROM flavors WHERE record_id = ?1", [id])?;
            // 新 blob 用不会重名的后缀，写失败或提交失败时旧行仍指向原文件；成功后才删旧文件
            let tag = format!(
                "-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            );
            writes = insert_flavors(&tx, &self.dir, id, &r.flavors, &tag)?;
        }
        reindex_record(&tx, id)?;
        let written = write_all(&writes).and_then(|()| tx.commit().map_err(CoreError::from));
        if let Err(e) = written {
            for (p, _) in &writes {
                let _ = std::fs::remove_file(p);
            }
            return Err(e);
        }
        for f in old_files {
            let _ = std::fs::remove_file(self.dir.join(f));
        }
        Ok(())
    }

    pub fn set_favorite(&self, id: i64, on: bool) -> Result<(), CoreError> {
        let changed = self.conn.execute(
            "UPDATE records SET pinned = ?1, favorite_excluded = NOT ?1
             WHERE id = ?2 AND snippet_body IS NULL AND meme IS NULL AND deleted_at IS NULL",
            params![on, id],
        )?;
        if changed == 0 {
            return Err(CoreError::InvalidSettings("只能对历史记录设置常用".into()));
        }
        Ok(())
    }

    /// 粘贴后计数；`move_to_top` 时历史记录移到最前；片段和表情包总是更新 `copied_at`（“上次使用”，M25 规则 10）。
    pub fn bump_use(&self, id: i64, move_to_top: bool, now_ms: i64) -> Result<(), CoreError> {
        self.conn.execute(
            "UPDATE records SET uses = uses + 1,
               copied_at = CASE WHEN snippet_body IS NOT NULL OR meme IS NOT NULL OR ?1 THEN ?2 ELSE copied_at END WHERE id = ?3",
            params![move_to_top, now_ms, id],
        )?;
        Ok(())
    }

    pub fn soft_delete(&mut self, ids: &[i64], now_ms: i64) -> Result<(), CoreError> {
        let tx = self.conn.transaction()?;
        for id in ids {
            tx.execute(
                "UPDATE records SET deleted_at = ?1 WHERE id = ?2",
                params![now_ms, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// 返回实际恢复的 id（不存在或未被删除的忽略）。
    pub fn undo_delete(&mut self, ids: &[i64]) -> Result<Vec<i64>, CoreError> {
        let tx = self.conn.transaction()?;
        let mut restored = Vec::new();
        let ignore_case = expansion_ignores_case(&tx)?;
        for &id in ids {
            let n = tx.execute(
                "UPDATE records SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL",
                [id],
            )?;
            if n > 0 {
                restored.push(id);
                // M25 规则 12：删除期间关键词被别的片段占了，恢复时清掉它的关键词与自动展开
                let cleared = tx.execute(
                    "UPDATE records SET snippet_keyword = NULL, snippet_auto = 0
                     WHERE id = ?1 AND snippet_body IS NOT NULL AND snippet_keyword IS NOT NULL
                       AND EXISTS (SELECT 1 FROM records o WHERE o.id != ?1 AND o.snippet_body IS NOT NULL
                         AND o.deleted_at IS NULL AND (o.snippet_keyword = records.snippet_keyword OR
                          (?2 AND records.snippet_auto = 1 AND o.snippet_auto = 1
                           AND o.snippet_keyword = records.snippet_keyword COLLATE NOCASE)))",
                    params![id, ignore_case],
                )?;
                if cleared > 0 {
                    reindex_record(&tx, id)?;
                }
            }
        }
        tx.commit()?;
        Ok(restored)
    }

    /// 仅当记录仍是那次软删除（`deleted_at` 相同）时彻底删除。
    pub fn purge_if_deleted_at(&mut self, id: i64, deleted_at: i64) -> Result<bool, CoreError> {
        let files = meme_files(&self.conn, &self.dir, &[id])?;
        let n = self.conn.execute(
            "DELETE FROM records WHERE id = ?1 AND deleted_at = ?2",
            [id, deleted_at],
        )?;
        if n > 0 {
            self.delete_files(id);
            remove_meme_files(&files);
        }
        Ok(n > 0)
    }

    pub fn purge_all_soft_deleted(&mut self) -> Result<Vec<i64>, CoreError> {
        self.delete_where("deleted_at IS NOT NULL", &[])
    }

    pub fn clear_history(&mut self) -> Result<Vec<i64>, CoreError> {
        self.delete_where(CLEARABLE_HISTORY, &[])
    }

    pub fn count_clearable(&self) -> Result<u32, CoreError> {
        Ok(self.conn.query_row(
            &format!("SELECT COUNT(*) FROM records WHERE {CLEARABLE_HISTORY}"),
            [],
            |r| r.get(0),
        )?)
    }

    /// 删除超过保留时长的普通历史记录；`None`（永久）不删。
    pub fn prune_retention(
        &mut self,
        retention_days: Option<u32>,
        now_ms: i64,
    ) -> Result<Vec<i64>, CoreError> {
        let Some(cutoff) = retention_cutoff(retention_days, now_ms) else {
            return Ok(Vec::new());
        };
        self.delete_where(
            &format!("{CLEARABLE_HISTORY} AND copied_at < ?1"),
            &[&cutoff],
        )
    }

    /// 两条规则（保留时长、最多条数）将删除的历史记录数，取并集。
    pub fn prune_preview(
        &self,
        retention_days: Option<u32>,
        max_records: u32,
        now_ms: i64,
    ) -> Result<u32, CoreError> {
        let cutoff = retention_cutoff(retention_days, now_ms).unwrap_or(i64::MIN);
        Ok(self.conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM (
                   SELECT id FROM records WHERE {CLEARABLE_HISTORY} AND copied_at < ?1
                   UNION
                   SELECT id FROM (SELECT id FROM records WHERE {CLEARABLE_HISTORY}
                     ORDER BY copied_at DESC, id DESC LIMIT -1 OFFSET ?2))"
            ),
            params![cutoff, max_records],
            |r| r.get(0),
        )?)
    }

    pub fn set_meta(&self, id: i64, meta: &Value) -> Result<(), CoreError> {
        self.conn.execute(
            "UPDATE records SET meta = ?1 WHERE id = ?2",
            params![serde_json::to_string(meta)?, id],
        )?;
        Ok(())
    }

    pub fn set_app_icon(&self, app_id: &str, path: &Path) -> Result<(), CoreError> {
        self.conn.execute(
            "UPDATE apps SET icon_path = ?1 WHERE id = ?2",
            params![path.display().to_string(), app_id],
        )?;
        Ok(())
    }

    /// 该应用的未删除记录 id（补全图标后逐条刷新前端）。
    pub fn ids_for_app(&self, app_id: &str) -> Result<Vec<i64>, CoreError> {
        ids_in(
            &self.conn,
            "SELECT id FROM records WHERE app_id = ?1 AND deleted_at IS NULL",
            &[&app_id],
        )
    }

    /// 按最多条数从可清理的历史中删去最旧记录（设置里调小上限时）。
    pub fn prune_capacity(&mut self, max_records: u32) -> Result<Vec<i64>, CoreError> {
        self.delete_where(
            &format!(
                "id IN (SELECT id FROM records WHERE {CLEARABLE_HISTORY}
                 ORDER BY copied_at DESC, id DESC LIMIT -1 OFFSET ?1)"
            ),
            &[&max_records],
        )
    }

    fn summary_row(&self, row: &Row) -> rusqlite::Result<RecordSummary> {
        let id: i64 = row.get(0)?;
        let kind: String = row.get(1)?;
        let kind = Kind::parse(&kind).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(1, Type::Text, "未知记录类型".into())
        })?;
        let icon: Option<String> = row.get(4)?;
        let app = row
            .get::<_, Option<String>>(3)?
            .map(|name| AppSummary { name, icon });
        let meta = parse_meta(row.get(10)?);
        let is_meme = row.get::<_, Option<String>>(16)?.is_some();
        let snippet_body = row.get::<_, Option<String>>(12)?.map(|b| {
            // 图片片段存空串，尺寸由 meta 现拼：缩略图任务晚于存片段时也能显示对
            if kind != Kind::Image || !b.is_empty() {
                return b;
            }
            let dim = |k| meta.as_ref().and_then(|m| m.get(k)?.as_u64());
            match (dim("w"), dim("h")) {
                (Some(w), Some(h)) => format!("图片 {w} × {h}"),
                _ => "图片".into(),
            }
        });
        Ok(RecordSummary {
            id,
            kind,
            title: row.get(2)?,
            app,
            copied_at: row.get(5)?,
            uses: row.get(6)?,
            favorite_override: if snippet_body.is_some() || is_meme {
                None
            } else {
                row.get(7)?
            },
            size: row.get::<_, i64>(8)? as u64,
            lang: row.get(9)?,
            thumb: existing(self.dir.join("thumbs").join(format!("{id}.png"))),
            // 平台读不出时长时写 0：未知值不显示，这里统一当作没有
            duration_sec: meta
                .as_ref()
                .and_then(|m| m.get("duration")?.as_f64())
                .filter(|&d| d > 0.0),
            ocr_state: row.get(11)?,
            snippet_body,
            snippet_keyword: row.get(18)?,
            snippet_auto: row.get(19)?,
            lines: row.get(13)?,
            url: row.get(14)?,
            file_count: row.get(15)?,
            qr_count: row.get(17)?,
            meme: row
                .get::<_, Option<String>>(16)?
                .and_then(|j| serde_json::from_str::<Value>(&j).ok())
                .and_then(|v| serde_json::from_value(v.get("info")?.clone()).ok()),
        })
    }

    /// 所有多行删除的入口：一个事务删行，提交后删文件。
    fn delete_where(&mut self, cond: &str, args: &[&dyn ToSql]) -> Result<Vec<i64>, CoreError> {
        let tx = self.conn.transaction()?;
        let ids = ids_in(&tx, &format!("SELECT id FROM records WHERE {cond}"), args)?;
        let files = meme_files(&tx, &self.dir, &ids)?;
        delete_rows(&tx, &ids)?;
        tx.commit()?;
        for &id in &ids {
            self.delete_files(id);
        }
        remove_meme_files(&files);
        Ok(ids)
    }

    /// 存一个表情包（库里按置顶存、豁免所有清理）：文件已由调用方写到 `memes/` 下。
    /// 只记文件名（在 meme JSON 的 `file` 里），不存路径和剪切板格式：粘贴时按当前数据目录现拼。
    /// 插入失败时 `memes/` 里的文件由调用方清理。
    pub fn add_meme(&mut self, m: NewMeme, now_ms: i64) -> Result<i64, CoreError> {
        let meme =
            serde_json::json!({ "info": m.info, "scene": m.scene, "file": m.file }).to_string();
        let meta = serde_json::json!({ "w": m.width, "h": m.height }).to_string();
        self.conn.execute(
            "INSERT INTO records(hash, kind, title, size, meta, search_text, py_text, copied_at,
               pinned, ocr_state, meme,search_original)
             VALUES (randomblob(16), 'image', ?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8,?9)",
            params![
                m.info.name,
                m.bytes as i64,
                meta,
                m.search.to_lowercase(),
                pinyin::index_text(&m.search),
                now_ms,
                ocr_state::SKIPPED,
                meme,
                m.search
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 表情包的做法 JSON（原样，公开侧不解析）；不是表情包时为 None。
    pub fn meme_scene(&self, id: i64) -> Result<Option<String>, CoreError> {
        let j: Option<String> = self
            .conn
            .query_row("SELECT meme FROM records WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(j.and_then(|j| serde_json::from_str::<Value>(&j).ok())
            .and_then(|v| v.get("scene")?.as_str().map(str::to_owned)))
    }

    /// 每个表情包（含撤销期内已删的）指向的文件与做法，原样拼成一段文字：启动时据此找出 `memes/` 下没人指向的文件。
    pub fn meme_refs(&self) -> Result<Vec<String>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT COALESCE(paths, '') || meme FROM records WHERE meme IS NOT NULL")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 未删除的表情包个数与文件字节数。
    pub fn meme_bytes(&self) -> Result<(u64, u64), CoreError> {
        let (n, b): (i64, i64) = self.conn.query_row(
            "SELECT count(*), COALESCE(sum(size), 0) FROM records WHERE meme IS NOT NULL AND deleted_at IS NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((n as u64, b as u64))
    }

    fn delete_files(&self, id: i64) {
        let blobs = self.dir.join("blobs").join(id.to_string());
        let mut results = vec![std::fs::remove_dir_all(blobs)];
        for sub in ["images", "thumbs"] {
            results.push(std::fs::remove_file(
                self.dir.join(sub).join(format!("{id}.png")),
            ));
        }
        for e in results.into_iter().filter_map(Result::err) {
            if e.kind() != ErrorKind::NotFound {
                log::debug!("删除记录 {id} 的文件失败：{e}");
            }
        }
    }
}

fn opt_str<'a>(r: &'a Row<'_>, i: usize) -> rusqlite::Result<Option<&'a str>> {
    r.get_ref(i)?
        .as_str_or_null()
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, Type::Text, Box::new(e)))
}

// 仅分解拉丁字母并去掉其后的常见组合重音。其他文字和变体选择符原样保留。
fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, 'À'..='Ö'|'Ø'..='ö'|'ø'..='ɏ'|'Ḁ'..='ỿ')
}

fn fold_latin(s: &str) -> String {
    use unicode_normalization::char::decompose_canonical;
    let mut latin = false;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if latin && ('\u{300}'..='\u{36f}').contains(&c) {
            continue;
        }
        latin = is_latin(c);
        if latin && !c.is_ascii() {
            decompose_canonical(c, |d| {
                if !('\u{300}'..='\u{36f}').contains(&d) {
                    out.push(d)
                }
            });
        } else {
            out.push(c);
        }
    }
    out
}

impl SearchOptions {
    /// 来源应用建议仍支持省略空格和从头匹配拼音。
    pub fn name_matches(self, name: &str, q: &str) -> bool {
        let q = q.trim();
        if q.is_empty() || (q.is_ascii() && q.len() < 2) {
            return false;
        }
        let n = self.normalize(name);
        let needle = self.normalize(q);
        n.contains(&needle)
            || n.replace(' ', "").contains(&needle)
            || (self.pinyin != PinyinMode::Off
                && pinyin::name_pinyin_matches(name, &q.to_lowercase()))
    }

    fn normalize(self, s: &str) -> String {
        let text = if self.match_case {
            s.to_owned()
        } else {
            s.to_lowercase()
        };
        if self.fold_accents && !text.is_ascii() {
            fold_latin(&text)
        } else {
            text
        }
    }
}

// 点号和下划线属于文件名或标识符内部，node.js 对 js 是子串命中。
fn field_rank(s: &str, q: &str) -> u8 {
    let mut rank = 3;
    for (i, _) in s.match_indices(q) {
        let prev = s[..i].chars().next_back();
        if prev.is_none_or(|c| c == '\n')
            && (i + q.len() == s.len() || s[i + q.len()..].starts_with('\n'))
        {
            return 0;
        }
        if prev.is_none_or(|c| !c.is_alphanumeric() && !matches!(c, '.' | '_')) {
            // 词首已经优于所有子串，只需再检查后续字段是否完全相等。
            return if s[i + q.len()..].split('\n').skip(1).any(|field| field == q) {
                0
            } else {
                1
            };
        } else {
            rank = rank.min(2);
        }
    }
    rank
}

/// 搜索的 WHERE 片段与它另用的命名参数（`q` 已小写；`:q` 即 `q` 本身，由 `search_hits` 统一绑定）。
/// ≥ 3 个字符走 trigram 索引（`:lit` 是 `MATCH` 的短语查询，双引号加倍转义），子串语义与 instr 相同；
/// 1–2 个字符 trigram 无法索引，仍顺序扫描 `search_text`（短词命中多，instr 遇首个命中即停，并不慢）。
/// ≥ 3 个字母时再并上 `fts_py` 的拼音匹配（`:py`，见 `pinyin::match_expr`）；
/// 正好 2 个字母的拼音查询只按标题首字母，取全部未删除行（`1`），由 `search_hits` 在 Rust 里判断。
fn search_sql(q: &str, py: bool) -> (&'static str, Vec<(&'static str, String)>) {
    if q.chars().count() < 3 {
        let clause = if py {
            "1"
        } else {
            "instr(search_text, :q) > 0"
        };
        return (clause, vec![]);
    }
    let lit = (":lit", format!("\"{}\"", q.replace('"', "\"\"")));
    match py.then(|| pinyin::match_expr(q)).flatten() {
        None => (
            "id IN (SELECT rowid FROM fts WHERE search_text MATCH :lit)",
            vec![lit],
        ),
        Some(py) => (
            "(id IN (SELECT rowid FROM fts WHERE search_text MATCH :lit) OR id IN (SELECT rowid FROM fts_py WHERE py_text MATCH :py))",
            vec![lit, (":py", py)],
        ),
    }
}

/// 可识别文字的记录：图片记录，或文件列表里有图片文件的文件记录。
/// `paths` 是 JSON 字符串数组，每个路径以 `.ext"` 结束，用 LIKE 判断扩展名（文件记录只有几千行，不需要索引）。
fn ocr_eligible_sql() -> String {
    let exts = crate::detect::IMAGE_EXTS
        .iter()
        .map(|e| format!("lower(paths) LIKE '%.{e}\"%'"))
        .collect::<Vec<_>>()
        .join(" OR ");
    // 表情包是自己做的图，不识别文字（搜索只认名字、文字、情绪和风格）
    format!("meme IS NULL AND (kind = 'image' OR (kind = 'file' AND ({exts})))")
}

/// 规范化关键词在 `text` 中首次出现处前后各取 12 个字符，保留原文大小写；被截断的一侧加 `…`。
/// ponytail: 按字符小写定位，与整串 `to_lowercase` 只在希腊词尾 Σ 这类上下文相关规则上不同，此时不给片段。
fn snippet(text: &str, q: &str, opts: SearchOptions) -> Option<String> {
    const CTX: usize = 12;
    let chars: Vec<char> = text.chars().collect();
    let mut lower = String::new();
    let mut starts = Vec::with_capacity(chars.len());
    let mut latin = false;
    for &c in &chars {
        if opts.fold_accents && latin && ('\u{300}'..='\u{36f}').contains(&c) {
            starts.push(*starts.last()?);
            continue;
        }
        latin = is_latin(c);
        starts.push(lower.len());
        let mut append = |ch: char| {
            if opts.fold_accents && is_latin(ch) && !ch.is_ascii() {
                lower.push_str(&fold_latin(&ch.to_string()));
            } else if !(opts.fold_accents && latin && ('\u{300}'..='\u{36f}').contains(&ch)) {
                lower.push(ch);
            }
        };
        if opts.match_case {
            append(c);
        } else {
            c.to_lowercase().for_each(append);
        }
    }
    let at = lower.find(q)?;
    let first = starts.partition_point(|&b| b < at);
    let end = starts.partition_point(|&b| b < at + q.len());
    let (from, to) = (first.saturating_sub(CTX), (end + CTX).min(chars.len()));
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    out.extend(&chars[from..to]);
    if to < chars.len() {
        out.push('…');
    }
    Some(out)
}

fn ids_in(conn: &Connection, sql: &str, args: &[&dyn ToSql]) -> Result<Vec<i64>, CoreError> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(args, |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn delete_rows(conn: &Connection, ids: &[i64]) -> Result<(), CoreError> {
    let mut stmt = conn.prepare("DELETE FROM records WHERE id = ?1")?;
    for id in ids {
        stmt.execute([id])?;
    }
    Ok(())
}

fn write_all(writes: &[(PathBuf, &[u8])]) -> Result<(), CoreError> {
    for (path, data) in writes {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, data)?;
    }
    Ok(())
}

fn retention_cutoff(days: Option<u32>, now_ms: i64) -> Option<i64> {
    days.map(|d| now_ms - i64::from(d) * DAY_MS)
}

/// 损坏的 meta 视为无。
fn parse_meta(raw: Option<String>) -> Option<Value> {
    raw.and_then(|m| serde_json::from_str(&m).ok())
}

/// 片段内容：不能为空白，不超过采集上限（M25 规则 5）。
pub fn check_snippet_text(text: &str) -> Result<(), CoreError> {
    if text.trim().is_empty() {
        return Err(CoreError::InvalidSettings("请填写内容".into()));
    }
    // 上限与采集一致（M01 规则 9、M25 规则 5）
    if text.len() > capture::MAX_TEXT_BYTES {
        return Err(CoreError::InvalidSettings(format!(
            "内容不能超过 {} MB",
            capture::MAX_TEXT_BYTES >> 20
        )));
    }
    Ok(())
}

/// 记录现有 flavor 登记的 blob 相对路径。
fn blob_files(tx: &Connection, id: i64) -> Result<Vec<String>, CoreError> {
    let mut stmt =
        tx.prepare("SELECT file FROM flavors WHERE record_id = ?1 AND file IS NOT NULL")?;
    let v = stmt
        .query_map([id], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(v)
}

/// 写 flavor 行（≤ `INLINE_MAX` 内联，否则登记 `blobs/<id>/<n>`），返回待写的大文件。
fn insert_flavors<'a>(
    tx: &Connection,
    dir: &Path,
    id: i64,
    flavors: &'a [Flavor],
    tag: &str,
) -> Result<Vec<(PathBuf, &'a [u8])>, CoreError> {
    let mut writes = Vec::new();
    for (n, f) in flavors.iter().enumerate() {
        let (data, file) = if f.data.len() <= INLINE_MAX {
            (Some(&f.data[..]), None)
        } else {
            let rel = format!("blobs/{id}/{n}{tag}");
            writes.push((dir.join(&rel), &f.data[..]));
            (None, Some(rel))
        };
        tx.execute(
            "INSERT INTO flavors(record_id, item, format, data, file) VALUES (?1,?2,?3,?4,?5)",
            params![id, i64::from(f.item), f.format, data, file],
        )?;
    }
    Ok(writes)
}

fn expansion_ignores_case(tx: &Connection) -> Result<bool, rusqlite::Error> {
    let raw: Option<String> = tx
        .query_row("SELECT value FROM kv WHERE key='settings'", [], |row| {
            row.get(0)
        })
        .optional()?;
    // 与宽松设置读取一致，只有明确的布尔 false 才取消大小写区分。
    Ok(raw
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .is_some_and(|v| v["expansionMatchCase"] == false))
}

/// 校验并规整片段的关键词与自动展开（M25 规则 12、14）：返回写库的值。
fn check_meta(
    tx: &Connection,
    id: Option<i64>,
    kind: &str,
    meta: &SnippetMeta,
) -> Result<(Option<String>, bool), CoreError> {
    let kw = snippet_keyword(meta.keyword.as_deref().unwrap_or(""))?;
    if meta.auto_expand {
        if kw.is_none() {
            return Err(CoreError::InvalidSettings("先填关键词才能自动展开".into()));
        }
        if !matches!(kind, "text" | "code" | "link") {
            return Err(CoreError::InvalidSettings(
                "图片和文件片段不能自动展开".into(),
            ));
        }
    }
    if let Some(k) = &kw {
        // SQLite 内置 NOCASE 仅折叠 ASCII，与输入缓冲区一致。导入也走此校验。
        let ignore_case = meta.auto_expand && expansion_ignores_case(tx)?;
        let other: Option<String> = tx
            .query_row(
                "SELECT title FROM records WHERE snippet_body IS NOT NULL AND deleted_at IS NULL
                   AND (snippet_keyword = ?1 OR (?3 AND snippet_auto = 1 AND snippet_keyword = ?1 COLLATE NOCASE)) AND id != ?2",
                params![k, id.unwrap_or(-1), ignore_case],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(name) = other {
            return Err(CoreError::InvalidSettings(format!(
                "关键词“{k}”已被片段“{name}”使用"
            )));
        }
    }
    Ok((kw, meta.auto_expand))
}

/// 按行里的名字、内容和识别文字重算片段、文件的 `search_text` 与 `py_text`（M25 规则 10）。
/// 口径与采集一致：内容部分走 `capture::content_search_text`，识别文字与 `set_ocr`、二维码内容与 `set_qr` 的追加方式相同。
fn reindex_record(tx: &Connection, id: i64) -> Result<(), CoreError> {
    #[allow(clippy::type_complexity)]
    let (title, text, link_title, paths, ocr_text, qr, keyword): (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = tx.query_row(
        "SELECT title, text, link_title, paths, ocr_text, qr, snippet_keyword FROM records WHERE id = ?1",
        [id],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        },
    )?;
    let paths: Vec<PathBuf> = paths
        .and_then(|p| serde_json::from_str::<Vec<String>>(&p).ok())
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let content = capture::content_search_text(text.as_deref(), link_title.as_deref(), &paths);
    let mut search = title.to_lowercase();
    if let Some(k) = keyword {
        search = format!("{search} {}", k.to_lowercase());
    }
    if !content.is_empty() {
        search = format!("{search}\n{content}");
    }
    let mut py = pinyin::index_text(&format!("{title}\n{content}"));
    let extra: Option<(String, Option<String>)> = tx
        .query_row(
            "SELECT search_original, (SELECT name FROM apps WHERE apps.id=records.app_id)
         FROM records WHERE id=?1 AND kind='file' AND search_original IS NOT NULL",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((original, app)) = extra {
        if let Some(app) = app {
            search.push('\n');
            search.push_str(&app.to_lowercase());
        }
        search.push('\n');
        search.push_str(&original.to_lowercase());
        py = pinyin::index_text(&search);
    }
    if let Some(o) = ocr_text.filter(|o| !o.is_empty()) {
        search = format!("{search}\n{}", o.to_lowercase());
        let p = pinyin::index_text(&o);
        if !p.is_empty() {
            py = format!("{py}\n{p}");
        }
    }
    // 存的 JSON 已按 set_qr 排好序；坏 JSON 当没有码
    let codes: Vec<QrCode> = qr
        .and_then(|q| serde_json::from_str(&q).ok())
        .unwrap_or_default();
    if !codes.is_empty() {
        let t: Vec<String> = codes.iter().map(|c| c.text.to_lowercase()).collect();
        search = format!("{search}\n{}", t.join("\n"));
    }
    tx.execute(
        "UPDATE records SET search_text = ?1, py_text = ?2 WHERE id = ?3",
        params![search, py, id],
    )?;
    Ok(())
}

/// 表情包文件在当前数据目录下的路径：meme JSON 里的 `file`；早先写的行没有它，取 `paths` 里那个路径的文件名。
/// 只认 `memes/` 下的一个文件名（挡掉 `..` 和带目录的），其余为 None。
fn meme_path(dir: &Path, meme: &str, paths: Option<&str>) -> Option<PathBuf> {
    let file = serde_json::from_str::<Value>(meme)
        .ok()
        .and_then(|v| v.get("file")?.as_str().map(str::to_owned))
        .or_else(|| {
            let list: Vec<String> = serde_json::from_str(paths?).ok()?;
            let p = Path::new(list.first()?);
            Some(p.file_name()?.to_str()?.to_owned())
        })?;
    // memes/ 由应用自己维护，不解析符号链接
    let plain = Path::new(&file).file_name().and_then(|n| n.to_str()) == Some(file.as_str());
    plain.then(|| dir.join("memes").join(file))
}

/// 这些记录里表情包指向的文件（按当前数据目录拼出）。
fn meme_files(conn: &Connection, dir: &Path, ids: &[i64]) -> Result<Vec<PathBuf>, CoreError> {
    let mut out = Vec::new();
    let mut stmt =
        conn.prepare("SELECT meme, paths FROM records WHERE id = ?1 AND meme IS NOT NULL")?;
    for &id in ids {
        let row: Option<(String, Option<String>)> = stmt
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        out.extend(row.and_then(|(m, p)| meme_path(dir, &m, p.as_deref())));
    }
    Ok(out)
}

fn remove_meme_files(files: &[PathBuf]) {
    for f in files {
        if let Err(e) = std::fs::remove_file(f)
            && e.kind() != ErrorKind::NotFound
        {
            log::debug!("删除表情包文件失败：{e}");
        }
    }
}

fn existing(p: PathBuf) -> Option<String> {
    p.exists().then(|| p.display().to_string())
}

fn make_dirs(dir: &Path) -> std::io::Result<()> {
    for sub in SUBDIRS {
        std::fs::create_dir_all(dir.join(sub))?;
    }
    Ok(())
}

/// 依次执行没跑过的迁移，每个版本一个事务；返回升到版本 6 时补建拼音索引的行数（没跑迁移 6 时为 0）。
fn migrate(conn: &mut Connection) -> Result<usize, CoreError> {
    let current: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let mut filled = 0;
    for (v, sql) in (1u32..).zip(MIGRATIONS).skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        // 只标记首次建库。用户一直未保存设置时，重启也能区分新装和旧库。
        if v == 1 {
            tx.execute(
                "INSERT INTO kv(key,value) VALUES ('localeDefaults','1')",
                [],
            )?;
        }
        // 迁移 6 新增 py_text：旧行在同一个事务里补建，中途退出整体回滚，下次启动从版本 5 重来，不会留下 NULL 行
        if v == 6 {
            filled = backfill_pinyin(&tx)?;
        }
        tx.pragma_update(None, "user_version", v)?;
        tx.commit()?;
    }
    Ok(filled)
}

/// 给升级前的旧记录补 `py_text`：正文前 `PY_MAX_CHARS` 个字符的索引，识别文字有汉字时再另起一行接上它的索引
/// （与新记录 `set_ocr` 的结果一致，识别文字常在长正文之后，超出上限也能搜到）。逐行读写，不把整表收进内存；返回补了多少行。
fn backfill_pinyin(conn: &Connection) -> Result<usize, CoreError> {
    let mut read = conn.prepare(
        "SELECT id, substr(search_text, 1, ?1), ocr_text FROM records WHERE py_text IS NULL",
    )?;
    let mut write = conn.prepare("UPDATE records SET py_text = ?1 WHERE id = ?2")?;
    let mut rows = read.query([pinyin::PY_MAX_CHARS as i64])?;
    let mut n = 0;
    while let Some(r) = rows.next()? {
        let (id, text, ocr): (i64, String, Option<String>) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let mut py = pinyin::index_text(&text);
        if let Some(o) = ocr
            .map(|o| pinyin::index_text(&o))
            .filter(|o| !o.is_empty())
        {
            py.push('\n');
            py.push_str(&o);
        }
        write.execute(params![py, id])?;
        n += 1;
    }
    if n > 0 {
        log::info!("拼音索引补建 {n} 条");
    }
    Ok(n)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::MemeInfo;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    pub(crate) fn tmp() -> PathBuf {
        std::env::temp_dir().join(format!(
            "xpaste-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, SeqCst)
        ))
    }

    #[test]
    fn open_creates_schema_and_dirs() {
        let dir = tmp();
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        for sub in ["blobs", "images", "thumbs", "icons"] {
            assert!(dir.join(sub).is_dir());
        }
        let tables: Vec<String> = s
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'fts%' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(tables, ["apps", "flavors", "kv", "records"]);
        // 搜索索引是外部内容表：只有索引影子表，没有正文副本
        let shadow: Vec<String> = s
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE name LIKE 'fts%' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(
            shadow.contains(&"fts".to_string()) && !shadow.contains(&"fts_content".to_string()),
            "{shadow:?}"
        );
    }

    #[test]
    fn color_rows_become_text_after_migration() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.pragma_update(None, "user_version", 1).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text) VALUES (x'01', 'color', '#6F8BFF', ' #6f8bff\n', 1, 9, '#6f8bff')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let row: (String, String) = s
            .conn
            .query_row("SELECT kind, title FROM records", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(row, ("text".into(), "#6f8bff".into()));
        assert_eq!(s.list_summaries().unwrap()[0].kind, Kind::Text);
    }

    #[test]
    fn migration_4_adds_ocr_columns_and_opens_old_db() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.pragma_update(None, "user_version", 3).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, copied_at, size, search_text) VALUES (x'03', 'image', '截图', 1, 9, '截图')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let l = s.list_summaries().unwrap();
        assert_eq!(
            (l[0].kind, l[0].ocr_state),
            (Kind::Image, ocr_state::PENDING)
        );
        assert_eq!(s.detail(l[0].id).unwrap().unwrap().ocr_text, None);
    }

    fn qr_at(text: &str, x: f32, y: f32) -> QrCode {
        QrCode {
            text: text.into(),
            x,
            y,
            w: 0.2,
            h: 0.2,
        }
    }

    #[test]
    fn migration_11_adds_qr_column_and_opens_old_db() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..10] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 10).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, copied_at, size, search_text) VALUES (x'03', 'image', '截图', 1, 9, '截图')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let l = s.list_summaries().unwrap();
        assert_eq!(l[0].qr_count, 0);
        assert!(s.detail(l[0].id).unwrap().unwrap().qr.is_empty());
    }

    #[test]
    fn migration_12_adds_snippet_keyword_columns() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..11] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 11).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text, pinned, snippet_body)
             VALUES (x'04', 'text', '旧片段', 'x', 1, 1, '旧片段', 1, 'x')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let r = &s.list_summaries().unwrap()[0];
        assert_eq!(r.snippet_keyword, None);
        assert!(!r.snippet_auto);
    }

    /// M22 规则 7、16：升级时把识别失败的图片一次性改为“已跳过”（补识别会处理，关着补识别时仍可手动重新识别），其他状态不动
    #[test]
    fn migration_13_requeues_failed_ocr() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..12] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 12).unwrap();
        for (hash, state) in [("x'05'", ocr_state::FAILED), ("x'06'", ocr_state::TEXT)] {
            old.execute(
                &format!(
                    "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text, ocr_state)
                     VALUES ({hash}, 'image', '图', '', 1, 1, '图', {state})"
                ),
                [],
            )
            .unwrap();
        }
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let state = |hash: &[u8]| {
            let id: i64 = s
                .conn
                .query_row("SELECT id FROM records WHERE hash = ?1", [hash], |r| {
                    r.get(0)
                })
                .unwrap();
            s.ocr_state(id).unwrap()
        };
        assert_eq!(state(&[5]), Some(ocr_state::SKIPPED));
        assert_eq!(state(&[6]), Some(ocr_state::TEXT));
    }

    fn kw(k: &str, auto: bool) -> SnippetMeta {
        SnippetMeta {
            keyword: Some(k.into()),
            auto_expand: auto,
        }
    }

    #[test]
    fn expand_conflicts_checked_on_save_create_and_edit() {
        let mut s = mem();
        s.create_snippet("签名", "a", &kw(";sig", true), 1).unwrap();
        let other = s
            .create_snippet("另一份", "b", &kw(";SIG", true), 2)
            .unwrap();
        let cfg = Settings {
            expansion_match_case: false,
            ..Settings::default()
        };
        let error = s.save_settings(&cfg).unwrap_err().to_string();
        assert!(error.contains(";sig") && error.contains(";SIG"));
        assert!(s.load_settings().expansion_match_case);
        s.update_snippet(other, "另一份", None, &kw(";SIG", false))
            .unwrap();
        s.save_settings(&cfg).unwrap();
        assert!(
            s.update_snippet(other, "另一份", None, &kw(";SIG", true))
                .is_err()
        );
        assert!(
            s.create_snippet("再次导入", "c", &kw(";Sig", true), 3)
                .is_err()
        );
    }

    #[test]
    fn expand_undo_after_case_change_clears_ambiguous_keyword() {
        let mut s = mem();
        let id = s.create_snippet("签名", "a", &kw(";sig", true), 1).unwrap();
        s.soft_delete(&[id], 2).unwrap();
        s.create_snippet("另一份", "b", &kw(";SIG", true), 3)
            .unwrap();
        s.save_settings(&Settings {
            expansion_match_case: false,
            ..Settings::default()
        })
        .unwrap();
        s.undo_delete(&[id]).unwrap();
        assert_eq!(s.auto_snippets().unwrap().len(), 1);
        assert_eq!(s.snippet_text(id).unwrap().as_deref(), Some("a"));
    }

    #[test]
    fn keyword_unique_case_sensitive() {
        let mut s = mem();
        let a = s
            .create_snippet("查看 hostname", "cat /etc/hostname", &kw("hsn", true), 1)
            .unwrap();
        assert!(s.create_snippet("大写", "x", &kw("HSN", true), 2).is_ok());
        let e = s
            .create_snippet("重名", "y", &kw("hsn", true), 3)
            .unwrap_err();
        assert_eq!(e.to_string(), "关键词“hsn”已被片段“查看 hostname”使用");
        s.update_snippet(a, "查看 hostname", None, &kw("hsn", true))
            .unwrap();
    }

    #[test]
    fn auto_expand_needs_keyword_and_text_kind() {
        let mut s = mem();
        let none = SnippetMeta {
            keyword: None,
            auto_expand: true,
        };
        let e = s.create_snippet("n", "t", &none, 1).unwrap_err();
        assert_eq!(e.to_string(), "先填关键词才能自动展开");
        let src = added(&mut s, &rec_image_flavors(1), 1);
        let e = s.save_snippet(src, "图", &kw("tu", true), 2).unwrap_err();
        assert_eq!(e.to_string(), "图片和文件片段不能自动展开");
        // 不勾自动展开时，图片片段可以有关键词
        assert!(s.save_snippet(src, "图", &kw("tu", false), 3).is_ok());
    }

    #[test]
    fn keyword_is_searchable_and_in_summary() {
        let mut s = mem();
        let id = s
            .create_snippet("查看", "cat /etc/hostname", &kw("hsnx", false), 1)
            .unwrap();
        assert!(s.search_hits("hsnx").unwrap().iter().any(|h| h.id == id));
        let r = s.summary(id).unwrap().unwrap();
        assert_eq!(r.snippet_keyword.as_deref(), Some("hsnx"));
        assert!(!r.snippet_auto);
    }

    #[test]
    fn undo_delete_clears_clashing_keyword() {
        let mut s = mem();
        let m = kw("hsn", true);
        let a = s.create_snippet("A", "a", &m, 1).unwrap();
        s.soft_delete(&[a], 2).unwrap();
        let b = s.create_snippet("B", "b", &m, 3).unwrap();
        assert_eq!(s.undo_delete(&[a]).unwrap(), vec![a]);
        let ra = s.summary(a).unwrap().unwrap();
        assert_eq!((ra.snippet_keyword, ra.snippet_auto), (None, false));
        assert_eq!(
            s.summary(b).unwrap().unwrap().snippet_keyword.as_deref(),
            Some("hsn")
        );
    }

    #[test]
    fn auto_snippets_lists_only_allowed_live() {
        let mut s = mem();
        let a = s.create_snippet("a", "aa", &kw("k1", true), 1).unwrap();
        s.create_snippet("b", "bb", &kw("k2", false), 2).unwrap();
        let c = s.create_snippet("c", "cc", &kw("k3", true), 3).unwrap();
        s.soft_delete(&[c], 4).unwrap();
        assert_eq!(s.auto_snippets().unwrap(), vec![(a, "k1".to_string())]);
        assert_eq!(s.snippet_text(a).unwrap().as_deref(), Some("aa"));
        assert_eq!(s.snippet_text(c).unwrap(), None);
    }

    #[test]
    fn set_qr_sorts_codes_and_appends_search_text() {
        let mut s = mem();
        let img = added(&mut s, &rec_image(1), 1);
        let a = qr_at("https://b.example/2", 0.6, 0.5);
        let b = qr_at("https://a.example/1", 0.1, 0.5);
        let c = qr_at("WIFI:S:Office;T:WPA;P:pw;;", 0.4, 0.05);
        assert!(s.set_qr(img, &[a.clone(), b.clone(), c.clone()]).unwrap());
        let d = s.detail(img).unwrap().unwrap();
        assert_eq!(d.qr, vec![c, b, a]);
        assert_eq!(d.summary.qr_count, 3);
        let hits = s.search_hits("a.example").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].qr);
        assert_eq!(hits[0].snippet.as_deref(), Some("https://a.example/1"));
        assert!(!s.set_qr(img, &[]).unwrap());
        assert!(!s.set_qr(img + 100, &[qr_at("x", 0.0, 0.0)]).unwrap());
    }

    #[test]
    fn malformed_qr_json_does_not_break_summaries() {
        let mut s = mem();
        let img = added(&mut s, &rec_image(1), 1);
        s.conn
            .execute("UPDATE records SET qr = 'not json' WHERE id = ?1", [img])
            .unwrap();
        let l = s.list_summaries().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].qr_count, 0);
    }

    #[test]
    fn set_qr_twice_does_not_duplicate_search_text() {
        let mut s = mem();
        let img = added(&mut s, &rec_image(1), 1);
        let a = qr_at("Https://Once.example", 0.1, 0.1);
        assert!(s.set_qr(img, std::slice::from_ref(&a)).unwrap());
        assert!(s.set_qr(img, std::slice::from_ref(&a)).unwrap());
        let st: String = s
            .conn
            .query_row(
                "SELECT search_text FROM records WHERE id = ?1",
                [img],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(st.matches("https://once.example").count(), 1);
    }

    #[test]
    fn search_prefers_ocr_snippet_over_qr() {
        let mut s = mem();
        let img = added(&mut s, &rec_image(1), 1);
        s.set_ocr(img, ocr_state::TEXT, Some("扫码访问 shop.example 领券"))
            .unwrap();
        s.set_qr(img, &[qr_at("https://shop.example/c", 0.1, 0.1)])
            .unwrap();
        let hits = s.search_hits("shop.example").unwrap();
        assert!(!hits[0].qr);
        assert_eq!(
            hits[0].snippet.as_deref(),
            Some("扫码访问 shop.example 领券")
        );
    }

    #[test]
    fn summary_reports_lines_url_and_files() {
        let s = Store::open(&tmp()).unwrap();
        let rows = [
            ("text", "a", Some("a\nb\n\nc\n"), None, None),
            ("text", "a", Some("a\n\n"), None, None),
            ("code", "一行", Some("一行"), None, None),
            ("link", "A 站", Some("https://a.io/x"), None, Some("A 站")),
            (
                "file",
                "a.txt",
                None,
                Some(r#"["/x/a.txt","/x/b.txt","/x/c.txt"]"#),
                None,
            ),
            ("image", "截图", None, Some(r#"["/x/a.png"]"#), None),
            ("video", "录屏", None, None, None),
            // 写坏的 paths 不能让整个列表读不出来
            ("file", "坏.txt", None, Some("not json"), None),
        ];
        for (i, (kind, title, text, paths, link_title)) in rows.iter().enumerate() {
            s.conn
                .execute(
                    "INSERT INTO records (hash, kind, title, text, paths, link_title, copied_at, size, search_text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, '')",
                    rusqlite::params![vec![i as u8], kind, title, text, paths, link_title, 100 - i as i64],
                )
                .unwrap();
        }
        let got: Vec<_> = s
            .list_summaries()
            .unwrap()
            .into_iter()
            .map(|r| (r.lines, r.url, r.file_count))
            .collect();
        let url = Some("https://a.io/x".to_string());
        assert_eq!(
            got,
            [
                (Some(4), None, None),
                (Some(1), None, None),
                (Some(1), None, None),
                (None, url, None),
                (None, None, Some(3)),
                (None, None, None),
                (None, None, None),
                (None, None, None),
            ]
        );
    }

    #[test]
    fn reopen_does_not_rerun_migrations() {
        let dir = tmp();
        drop(Store::open(&dir).unwrap());
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
    }

    #[test]
    fn migration_5_builds_search_index_for_existing_rows() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..4] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 4).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text) VALUES (x'05', 'text', '旧记录', 'x', 1, 1, '季度预算 budget 2026')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        // ≥ 3 字走索引，必须在重建后能命中
        assert_eq!(ids(&s, "budget").len(), 1);
        assert_eq!(ids(&s, "季度预算").len(), 1);
        assert_eq!(ids(&s, "预算").len(), 1);
    }

    #[test]
    fn search_index_follows_insert_update_and_delete() {
        let mut s = mem();
        let a = added(&mut s, &rec("Quarterly Budget 报告"), 1);
        let img = added(&mut s, &rec_image(7), 2);
        assert_eq!(ids(&s, "budget 报"), [a]);
        assert_eq!(ids(&s, "rly bud"), [a]);
        assert!(ids(&s, "预算").is_empty());
        // 识别文字追加进 search_text：触发器同步索引
        s.set_ocr(img, ocr_state::TEXT, Some("季度预算 2026"))
            .unwrap();
        assert_eq!(ids(&s, "季度预算"), [img]);
        assert_eq!(ids(&s, "2026"), [img]);
        // 软删除不改索引但被 deleted_at 过滤；硬删除后索引条目消失
        s.soft_delete(&[img], 3).unwrap();
        assert!(ids(&s, "季度预算").is_empty());
        assert!(s.purge_if_deleted_at(img, 3).unwrap());
        let n: i64 = s
            .conn
            .query_row(
                "SELECT count(*) FROM fts WHERE search_text MATCH '\"季度预算\"'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn insert_writes_py_text() {
        let mut s = mem();
        let id = added(&mut s, &rec("周四会议纪要"), 1);
        let py = py_text(&s, id).unwrap();
        assert!(py.contains("'hui'yi") && py.contains("HYJY"), "{py:?}");
        assert_eq!(fts_py_count(&s.conn, "\"'hui'yi\""), 1);
        assert_eq!(fts_py_count(&s.conn, "\"HYJY\""), 1);
        // 区分大小写：小写的首字母不命中大写的首字母行
        assert_eq!(fts_py_count(&s.conn, "\"hyjy\""), 0);
    }

    #[test]
    fn set_ocr_appends_pinyin() {
        let mut s = mem();
        let img = added(&mut s, &rec_image(7), 1);
        s.set_ocr(img, ocr_state::TEXT, Some("季度预算")).unwrap();
        let once = py_text(&s, img).unwrap();
        assert!(once.contains("'ji'du") && once.contains("JDYS"), "{once:?}");
        // 第二次识别与 search_text 同规则：不再追加
        s.set_ocr(img, ocr_state::TEXT, Some("季度预算")).unwrap();
        assert_eq!(py_text(&s, img).unwrap(), once);
    }

    #[test]
    fn set_ocr_without_han_keeps_py_text() {
        let mut s = mem();
        let img = added(&mut s, &rec_image(7), 1);
        let before = py_text(&s, img);
        s.set_ocr(img, ocr_state::TEXT, Some("Hello World 2026"))
            .unwrap();
        assert_eq!(py_text(&s, img), before);
    }

    /// 版本 5 的旧库，含两条还没有 py_text 的记录。
    fn v5_db_with_old_record() -> PathBuf {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..5] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 5).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text) VALUES
               (x'06', 'text', '旧记录', 'x', 1, 1, '季度预算 budget'), (x'08', 'text', '会议', 'y', 2, 1, '会议')",
            [],
        )
        .unwrap();
        dir
    }

    #[test]
    fn backfill_is_part_of_migration() {
        let dir = v5_db_with_old_record();
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let nulls: i64 = s
            .conn
            .query_row(
                "SELECT count(*) FROM records WHERE py_text IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(nulls, 0);
        assert_eq!(fts_py_count(&s.conn, "\"'ji'du\""), 1);
        assert_eq!(fts_py_count(&s.conn, "\"JDYS\""), 1);
        assert_eq!(fts_py_count(&s.conn, "\"'hui'yi\""), 1);
        drop(s);
        // 已是版本 6：即使人为清空 py_text，再次迁移也不会补建（补建只在升到版本 6 的那个事务里执行）
        let mut conn = Connection::open(dir.join("xpaste.db")).unwrap();
        conn.execute("UPDATE records SET py_text = NULL", [])
            .unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), 0);
        let nulls: i64 = conn
            .query_row(
                "SELECT count(*) FROM records WHERE py_text IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(nulls, 2);
    }

    #[test]
    fn upgrade_to_6_reports_backfilled_rows() {
        let dir = v5_db_with_old_record();
        let mut conn = Connection::open(dir.join("xpaste.db")).unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), 2);
    }

    #[test]
    fn backfill_indexes_ocr_text_separately() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..5] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 5).unwrap();
        // 识别文字接在 6000 字正文之后，超出 PY_MAX_CHARS：要单独从 ocr_text 补建
        let st = format!("{}\n季度预算", "一".repeat(6000));
        old.execute(
            "INSERT INTO records (hash, kind, title, paths, copied_at, size, search_text, ocr_text, ocr_state)
             VALUES (x'07', 'file', 'a.png', '[\"/a.png\"]', 1, 1, ?1, '季度预算', 2)",
            [&st],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(ids(&s, "jidu").len(), 1);
    }

    #[test]
    fn fts_py_follows_delete() {
        let mut s = mem();
        let id = added(&mut s, &rec("周四会议纪要"), 1);
        assert_eq!(fts_py_count(&s.conn, "\"'hui'yi\""), 1);
        s.soft_delete(&[id], 2).unwrap();
        assert!(s.purge_if_deleted_at(id, 2).unwrap());
        assert_eq!(fts_py_count(&s.conn, "\"'hui'yi\""), 0);
    }

    #[test]
    fn search_quotes_and_short_queries() {
        let mut s = mem();
        let a = added(&mut s, &rec("say \"hi\" now"), 1);
        assert_eq!(ids(&s, "\"hi\""), [a]);
        assert_eq!(ids(&s, "y \"h"), [a]);
        assert_eq!(ids(&s, "hi"), [a]);
        assert_eq!(ids(&s, "H"), [a]);
        // 两个字母的拼音查询不拼 SQL 拼音子句，取全部行，标题首字母在 search_hits 里用 Rust 判断
        assert_eq!(search_sql("ab", true), ("1", vec![]));
        assert_eq!(
            search_sql("a1", false),
            ("instr(search_text, :q) > 0", vec![])
        );
        assert_eq!(
            search_sql("预算书", true),
            (
                "id IN (SELECT rowid FROM fts WHERE search_text MATCH :lit)",
                vec![(":lit", "\"预算书\"".to_string())]
            )
        );
        let (clause, args) = search_sql("huiyi", true);
        assert!(clause.contains("MATCH :lit") && clause.contains("MATCH :py"));
        assert_eq!(
            args,
            [
                (":lit", "\"huiyi\"".to_string()),
                (":py", pinyin::match_expr("huiyi").unwrap())
            ]
        );
    }

    #[test]
    fn titles_become_searchable_after_migration() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.pragma_update(None, "user_version", 2).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, copied_at, size, search_text) VALUES (x'02', 'image', '截图 2026-10-20 03.20.png', 1, 9, 'ishot')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(ids(&s, "03.20").len(), 1);
        assert_eq!(ids(&s, "iShot").len(), 1);
    }

    #[test]
    fn settings_roundtrip() {
        let s = Store::open_in_memory(&tmp()).unwrap();
        let cfg = Settings {
            max_records: 1000,
            ..Settings::default()
        };
        s.save_settings(&cfg).unwrap();
        assert_eq!(s.load_settings(), cfg);
    }

    #[test]
    fn settings_without_record_survive_reopen_and_upgrade() {
        let dir = tmp();
        assert_eq!(
            Store::open(&dir).unwrap().load_settings().translate_primary,
            "system"
        );
        let db = Store::open(&dir).unwrap();
        assert_eq!(db.load_settings().pinyin_mode, "auto");
        db.conn
            .execute("DELETE FROM kv WHERE key='localeDefaults'", [])
            .unwrap();
        drop(db);
        let old = Store::open(&dir).unwrap();
        assert_eq!(old.load_settings().translate_primary, "zh-Hans");
        assert_eq!(old.load_settings().pinyin_mode, "on");
        assert!(old.kv_get("settings").unwrap().is_none());
    }

    #[test]
    fn missing_settings_are_default() {
        let s = Store::open_in_memory(&tmp()).unwrap();
        assert_eq!(s.load_settings(), Settings::default());
    }

    #[test]
    fn corrupt_settings_fall_back_to_default() {
        let s = Store::open_in_memory(&tmp()).unwrap();
        s.kv_set("settings", "{not json").unwrap();
        assert_eq!(s.load_settings(), Settings::default());
    }

    #[test]
    fn invalid_settings_fall_back_to_default() {
        let s = Store::open_in_memory(&tmp()).unwrap();
        s.kv_set("settings", r#"{"maxRecords":0}"#).unwrap();
        assert_eq!(
            s.load_settings(),
            Settings::from_json_lenient("{}").unwrap().0
        );
    }

    #[test]
    fn unreadable_field_falls_back_alone() {
        let s = Store::open_in_memory(&tmp()).unwrap();
        // 新版本加的取值（降级回旧版）、类型不对、未通过校验：只回落那一项
        s.kv_set(
            "settings",
            r#"{"maxRecords":1000,"recQuality":"lossless","recFps":120,"retentionDays":"x","hotkey":"Alt+Space"}"#,
        )
        .unwrap();
        let cfg = s.load_settings();
        let d = Settings::default();
        assert_eq!(cfg.max_records, 1000);
        assert_eq!(cfg.hotkey, "Alt+Space");
        assert_eq!(cfg.rec_quality, d.rec_quality);
        assert_eq!(cfg.rec_fps, d.rec_fps);
        assert_eq!(cfg.retention_days, d.retention_days);

        // 译文语言不在支持范围：只回落这一项
        s.kv_set("settings", r#"{"maxRecords":1000,"translateLang":"xx"}"#)
            .unwrap();
        let cfg = s.load_settings();
        assert_eq!(
            (cfg.max_records, cfg.translate_lang),
            (1000, d.translate_lang)
        );
    }

    #[test]
    fn old_panel_hotkey_on_shot_default_keeps_settings() {
        let s = Store::open_in_memory(&tmp()).unwrap();
        s.kv_set("settings", r#"{"hotkey":"Alt+Shift+A","maxRecords":1000}"#)
            .unwrap();
        let cfg = s.load_settings();
        assert_eq!(cfg.hotkey, "Alt+Shift+A");
        assert_eq!(cfg.shot_hotkey, "", "撞上截图默认值时停用截图快捷键");
        assert_eq!(cfg.max_records, 1000, "其余设置保留，不回落到默认值");
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let s = Store::open_in_memory(&tmp()).unwrap();
        let r = s.conn.execute(
            "INSERT INTO flavors(record_id,item,format,data) VALUES (999,0,'x',x'00')",
            [],
        );
        assert!(r.is_err());
    }

    use crate::capture::build_record;
    use crate::{
        AppInfo, Flavor, Kind, NewRecord, Snapshot, VideoInfo, VideoMeta, detect, ocr_state,
        snippet_name, text_flavor,
    };

    fn mem() -> Store {
        Store::open_in_memory(&tmp()).unwrap()
    }
    /// `fts_py` 里匹配 FTS 查询 `m` 的行数。
    fn fts_py_count(conn: &Connection, m: &str) -> i64 {
        conn.query_row(
            "SELECT count(*) FROM fts_py WHERE py_text MATCH ?1",
            [m],
            |r| r.get(0),
        )
        .unwrap()
    }
    fn py_text(s: &Store, id: i64) -> Option<String> {
        s.conn
            .query_row("SELECT py_text FROM records WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }
    /// `search_hits` 命中的 id，顺序不变。
    fn ids(s: &Store, q: &str) -> Vec<i64> {
        s.search_hits(q)
            .unwrap()
            .into_iter()
            .map(|h| h.id)
            .collect()
    }
    fn rec_of(snap: Snapshot) -> NewRecord {
        let kind = detect::kind(&snap);
        build_record(snap, kind, 0)
    }
    fn rec(t: &str) -> NewRecord {
        rec_of(Snapshot {
            text: Some(t.into()),
            ..Default::default()
        })
    }
    fn rec_image(seed: u8) -> NewRecord {
        rec_of(Snapshot {
            bitmap: Some(vec![0x89, b'P', b'N', b'G', seed]),
            ..Default::default()
        })
    }
    fn added(s: &mut Store, r: &NewRecord, at: i64) -> i64 {
        match s.insert_or_merge(r, at, 500).unwrap().0 {
            Upsert::Added(id) => id,
            Upsert::Merged(_) => panic!("expected new record"),
        }
    }
    fn rec_files(p: &[&str]) -> NewRecord {
        rec_of(Snapshot {
            file_paths: p.iter().map(Into::into).collect(),
            ..Default::default()
        })
    }

    #[test]
    fn detail_builds_video_info_from_meta_and_file() {
        let mut s = mem();
        let f = s.dir.join("clip.mp4");
        std::fs::write(&f, b"x").unwrap();
        let p = f.to_string_lossy().into_owned();
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec_files(&[&p]), 1, 500).unwrap() else {
            panic!()
        };
        let m = VideoMeta {
            duration_sec: 83.0,
            w: 1920,
            h: 1080,
            fps: 60.0,
            codec: "H.264".into(),
        };
        s.set_meta(id, &serde_json::to_value(&m).unwrap()).unwrap();
        let d = s.detail(id).unwrap().unwrap();
        assert_eq!(d.summary.duration_sec, Some(83.0));
        assert_eq!(
            d.video,
            Some(VideoInfo {
                src: Some(p),
                w: 1920,
                h: 1080,
                fps: 60.0,
                codec: "H.264".into()
            })
        );
        std::fs::remove_file(&f).unwrap();
        assert_eq!(s.detail(id).unwrap().unwrap().video.unwrap().src, None); // AC-M08-05
    }

    #[test]
    fn zero_duration_is_unknown() {
        let mut s = mem();
        let (Upsert::Added(id), _) = s
            .insert_or_merge(&rec_files(&["/x/a.mp4"]), 1, 500)
            .unwrap()
        else {
            panic!()
        };
        s.set_meta(id, &serde_json::json!({ "duration": 0.0 }))
            .unwrap();
        assert_eq!(s.detail(id).unwrap().unwrap().summary.duration_sec, None);
    }

    #[test]
    fn video_without_meta_is_zeroed_and_other_kinds_have_none() {
        let mut s = mem();
        let (Upsert::Added(v), _) = s
            .insert_or_merge(&rec_files(&["/definitely/missing.mov"]), 1, 500)
            .unwrap()
        else {
            panic!()
        };
        let d = s.detail(v).unwrap().unwrap();
        assert_eq!(
            d.video,
            Some(VideoInfo {
                src: None,
                w: 0,
                h: 0,
                fps: 0.0,
                codec: String::new()
            })
        );
        assert_eq!(d.summary.duration_sec, None);
        let (Upsert::Added(t), _) = s.insert_or_merge(&rec("a"), 2, 500).unwrap() else {
            panic!()
        };
        assert_eq!(s.detail(t).unwrap().unwrap().video, None);
    }

    #[test]
    fn insert_then_list() {
        let mut s = mem();
        s.insert_or_merge(&rec("a"), 1, 500).unwrap();
        let l = s.list_summaries().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].uses, 0);
        assert_eq!(l[0].kind, Kind::Text);
    }
    #[test]
    fn duplicate_merges_and_bumps() {
        let mut s = mem();
        let (u1, _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap();
        let (u2, _) = s.insert_or_merge(&rec("a"), 2, 500).unwrap();
        assert!(matches!(u1, Upsert::Added(_)));
        assert!(matches!(u2, Upsert::Merged(_)));
        let l = s.list_summaries().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].uses, 1);
        assert_eq!(l[0].copied_at, 2);
    }
    #[test]
    fn legacy_pins_become_manual_favorites_and_removal_persists() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for sql in &MIGRATIONS[..15] {
            old.execute_batch(sql).unwrap();
        }
        old.pragma_update(None, "user_version", 15).unwrap();
        old.execute(
            "INSERT INTO records(hash, kind, title, size, search_text, copied_at, uses, pinned)
             VALUES (X'01', 'text', 'a', 1, 'a', 10, 5, 1), (X'02', 'text', 'b', 1, 'b', 20, 3, 0)",
            [],
        )
        .unwrap();
        drop(old);
        let mut s = Store::open(&dir).unwrap();
        let rows = s.list_summaries().unwrap();
        assert_eq!(rows[0].favorite_override, None);
        assert_eq!(rows[1].favorite_override, Some(true));
        assert_eq!(s.clear_history().unwrap(), [2]);
        s.set_favorite(1, false).unwrap();
        drop(s);
        let s = Store::open(&dir).unwrap();
        let r = s.summary(1).unwrap().unwrap();
        assert_eq!(r.favorite_override, Some(false));
        assert_eq!((r.uses, r.copied_at), (5, 10));
        assert_eq!(s.count_clearable().unwrap(), 1);
        s.set_favorite(1, true).unwrap();
        let r = s.summary(1).unwrap().unwrap();
        assert_eq!(r.favorite_override, Some(true));
        assert_eq!((r.uses, r.copied_at), (5, 10));
    }

    #[test]
    fn removed_favorite_stays_excluded_after_reuse_and_can_be_cleared() {
        let mut s = mem();
        let id = added(&mut s, &rec("example"), 1);
        for now in 2..=4 {
            s.bump_use(id, true, now).unwrap();
        }
        s.set_favorite(id, false).unwrap();
        s.bump_use(id, false, 5).unwrap();
        s.insert_or_merge(&rec("example"), 6, 500).unwrap();
        let r = s.summary(id).unwrap().unwrap();
        assert_eq!((r.uses, r.copied_at), (5, 6));
        assert_eq!(r.favorite_override, Some(false));
        assert_eq!(s.count_clearable().unwrap(), 1);
        assert_eq!(s.clear_history().unwrap(), [id]);
    }

    #[test]
    fn favorite_duplicate_updates_time() {
        let mut s = mem();
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        s.set_favorite(id, true).unwrap();
        s.insert_or_merge(&rec("a"), 9, 500).unwrap();
        let l = s.list_summaries().unwrap();
        assert_eq!(l[0].copied_at, 9);
        assert_eq!(l[0].favorite_override, Some(true));
        assert_eq!(l[0].uses, 1);
    }
    #[test]
    fn merge_restores_soft_deleted() {
        let mut s = mem();
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        s.soft_delete(&[id], 5).unwrap();
        assert!(s.list_summaries().unwrap().is_empty());
        s.insert_or_merge(&rec("a"), 6, 500).unwrap();
        assert_eq!(s.list_summaries().unwrap().len(), 1);
    }
    #[test]
    fn max_records_drops_oldest_clearable() {
        let mut s = mem();
        for i in 0..3 {
            s.insert_or_merge(&rec(&format!("t{i}")), i, 500).unwrap();
        }
        let first = s.list_summaries().unwrap().last().unwrap().id;
        s.set_favorite(first, true).unwrap();
        // 手动加入常用的记录不占上限，插入后只删最早的一条普通记录
        let (_, removed) = s.insert_or_merge(&rec("new"), 10, 2).unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(s.list_summaries().unwrap().len(), 3);
        assert!(s.list_summaries().unwrap().iter().any(|r| r.id == first));
    }
    #[test]
    fn latest_live_id_skips_deleted_and_snippets() {
        let mut s = mem();
        assert_eq!(s.latest_live_id().unwrap(), None);
        let (Upsert::Added(a), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        let (Upsert::Added(b), _) = s.insert_or_merge(&rec("b"), 2, 500).unwrap() else {
            panic!()
        };
        // 片段的 copied_at 最新，也不算
        s.create_snippet("n", "片段", &SnippetMeta::default(), 3)
            .unwrap();
        assert_eq!(s.latest_live_id().unwrap(), Some(b));
        s.soft_delete(&[b], 4).unwrap();
        assert_eq!(s.latest_live_id().unwrap(), Some(a));
    }
    #[test]
    fn live_summary_hides_soft_deleted() {
        let mut s = mem();
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        assert_eq!(s.live_summary(id).unwrap().map(|r| r.id), Some(id));
        s.soft_delete(&[id], 2).unwrap();
        assert!(s.live_summary(id).unwrap().is_none());
        assert!(s.summary(id).unwrap().is_some());
    }
    #[test]
    fn prune_capacity_removes_oldest_clearable() {
        let mut s = mem();
        for i in 0..5 {
            s.insert_or_merge(&rec(&format!("t{i}")), i, 500).unwrap();
        }
        let oldest: Vec<i64> = s.list_summaries().unwrap()[3..]
            .iter()
            .map(|r| r.id)
            .collect();
        let mut removed = s.prune_capacity(3).unwrap();
        removed.sort();
        let mut want = oldest;
        want.sort();
        assert_eq!(removed, want);
        assert_eq!(s.list_summaries().unwrap().len(), 3);
    }
    #[test]
    fn ids_for_app_lists_live_records_of_that_app() {
        let mut s = mem();
        let app = |id: &str| {
            Some(AppInfo {
                id: id.into(),
                name: id.into(),
            })
        };
        let mut a = rec("a");
        a.app = app("x");
        let mut b = rec("b");
        b.app = app("x");
        let mut c = rec("c");
        c.app = app("y");
        let ids: Vec<i64> = [a, b, c]
            .iter()
            .map(|r| match s.insert_or_merge(r, 1, 500).unwrap().0 {
                Upsert::Added(id) | Upsert::Merged(id) => id,
            })
            .collect();
        s.soft_delete(&[ids[1]], 2).unwrap();
        assert_eq!(s.ids_for_app("x").unwrap(), [ids[0]]);
    }
    #[test]
    fn insert_is_atomic() {
        // 让 flavors 写入失败（例如 item 用负数触发 CHECK，或先断开外键目标），records 不应留下记录
        let mut s = mem();
        let mut r = rec("a");
        r.flavors.push(Flavor {
            item: u32::MAX,
            format: "x".into(),
            data: vec![],
        });
        // 实现时给 flavors.item 加 CHECK (item < 65536)，使该插入失败
        assert!(s.insert_or_merge(&r, 1, 500).is_err());
        assert!(s.list_summaries().unwrap().is_empty());
    }
    #[test]
    fn large_flavor_goes_to_blob_file() {
        let mut s = mem();
        let mut r = rec("a");
        r.flavors.push(Flavor {
            item: 0,
            format: "big".into(),
            data: vec![7; 1_048_577],
        });
        let (Upsert::Added(id), _) = s.insert_or_merge(&r, 1, 500).unwrap() else {
            panic!()
        };
        assert!(
            s.dir
                .join("blobs")
                .join(id.to_string())
                .read_dir()
                .unwrap()
                .count()
                >= 1
        );
        let back = s.flavors(id).unwrap();
        assert!(
            back.iter()
                .any(|f| f.format == "big" && f.data.len() == 1_048_577)
        );
    }
    #[test]
    fn soft_delete_many_and_undo_together() {
        let mut s = mem();
        let mut ids = Vec::new();
        for (i, t) in ["a", "b", "c"].into_iter().enumerate() {
            let (Upsert::Added(id), _) = s.insert_or_merge(&rec(t), 1 + i as i64, 500).unwrap()
            else {
                panic!()
            };
            ids.push(id);
        }
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        s.soft_delete(&[a, b], 9).unwrap();
        assert!(s.live_summary(a).unwrap().is_none());
        assert!(s.live_summary(b).unwrap().is_none());
        assert!(s.live_summary(c).unwrap().is_some());
        assert_eq!(s.undo_delete(&[a, b, 999]).unwrap(), vec![a, b]);
        assert!(s.live_summary(a).unwrap().is_some());
    }
    #[test]
    fn soft_delete_undo_and_purge() {
        let mut s = mem();
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        s.set_favorite(id, true).unwrap();
        s.soft_delete(&[id], 100).unwrap();
        assert_eq!(s.undo_delete(&[id]).unwrap(), vec![id]);
        assert_eq!(s.list_summaries().unwrap()[0].favorite_override, Some(true));
        s.soft_delete(&[id], 200).unwrap();
        assert!(!s.purge_if_deleted_at(id, 199).unwrap());
        assert!(s.purge_if_deleted_at(id, 200).unwrap());
        assert!(s.summary(id).unwrap().is_none());
    }
    #[test]
    fn startup_purges_leftover_soft_deletes() {
        let mut s = mem();
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        s.soft_delete(&[id], 1).unwrap();
        assert_eq!(s.purge_all_soft_deleted().unwrap(), vec![id]);
    }
    #[test]
    fn retention_prune_spares_manual_favorites() {
        let mut s = mem();
        let day = 86_400_000;
        let now = 40 * day;
        let (Upsert::Added(old), _) = s.insert_or_merge(&rec("old"), 1, 500).unwrap() else {
            panic!()
        };
        let (Upsert::Added(old_favorite), _) = s.insert_or_merge(&rec("oldp"), 2, 500).unwrap()
        else {
            panic!()
        };
        s.set_favorite(old_favorite, true).unwrap();
        s.insert_or_merge(&rec("fresh"), now - day, 500).unwrap();
        assert_eq!(s.prune_preview(Some(30), 500, now).unwrap(), 1);
        assert_eq!(s.prune_retention(Some(30), now).unwrap(), vec![old]);
        assert_eq!(s.prune_retention(None, now).unwrap(), Vec::<i64>::new());
    }
    #[test]
    fn prune_preview_counts_only_clearable_overflow() {
        let mut s = mem();
        for i in 0..5 {
            s.insert_or_merge(&rec(&format!("t{i}")), i, 500).unwrap();
        }
        let l = s.list_summaries().unwrap();
        s.set_favorite(l[4].id, true).unwrap();
        assert_eq!(s.prune_preview(None, 3, 100).unwrap(), 1);
    }
    #[test]
    fn clear_history_keeps_manual_favorites() {
        let mut s = mem();
        for i in 0..3 {
            s.insert_or_merge(&rec(&format!("t{i}")), i, 500).unwrap();
        }
        let id = s.list_summaries().unwrap()[0].id;
        s.set_favorite(id, true).unwrap();
        assert_eq!(s.count_clearable().unwrap(), 2);
        assert_eq!(s.clear_history().unwrap().len(), 2);
        assert_eq!(s.list_summaries().unwrap().len(), 1);
    }
    #[test]
    fn search_is_case_insensitive_substring() {
        let mut s = mem();
        s.insert_or_merge(&rec("Hello 会议"), 1, 500).unwrap();
        s.insert_or_merge(&rec("other"), 2, 500).unwrap();
        assert_eq!(ids(&s, "HELLO").len(), 1);
        assert_eq!(ids(&s, "会议").len(), 1);
        assert_eq!(ids(&s, "").len(), 2);
    }
    #[test]
    fn has_hash_sees_existing_records() {
        let mut s = mem();
        let r = rec("x");
        assert!(!s.has_hash(&r.hash).unwrap());
        s.insert_or_merge(&r, 1, 500).unwrap();
        assert!(s.has_hash(&r.hash).unwrap());
    }

    #[test]
    fn text_returns_full_text() {
        let mut s = mem();
        let big = "x".repeat(300 * 1024);
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec(&big), 1, 500).unwrap() else {
            panic!()
        };
        // 不受详情 200 KB 截断影响（M09 规则 7）
        assert_eq!(s.text(id).unwrap().unwrap().len(), 300 * 1024);
        assert_eq!(s.text(999).unwrap(), None);
    }

    #[test]
    fn detail_truncates_long_text_and_checks_files() {
        let mut s = mem();
        let big = "x".repeat(300 * 1024);
        let (Upsert::Added(id), _) = s.insert_or_merge(&rec(&big), 1, 500).unwrap() else {
            panic!()
        };
        let d = s.detail(id).unwrap().unwrap();
        assert!(d.truncated);
        assert_eq!(d.text.unwrap().len(), 200 * 1024);
        let (Upsert::Added(fid), _) = s
            .insert_or_merge(&rec_files(&["/definitely/missing.txt"]), 2, 500)
            .unwrap()
        else {
            panic!()
        };
        let d = s.detail(fid).unwrap().unwrap();
        assert_eq!(d.files.len(), 1);
        assert!(!d.files[0].exists);
        assert_eq!(d.files[0].ext, "txt");
    }
    #[test]
    fn deleting_record_removes_its_files() {
        let mut s = mem();
        let mut r = rec("a");
        r.bitmap = Some(vec![1, 2, 3]);
        let (Upsert::Added(id), _) = s.insert_or_merge(&r, 1, 500).unwrap() else {
            panic!()
        };
        let img = s.dir.join("images").join(format!("{id}.png"));
        assert!(img.exists());
        s.soft_delete(&[id], 1).unwrap();
        s.purge_if_deleted_at(id, 1).unwrap();
        assert!(!img.exists());
    }
    #[test]
    fn flavors_keep_insertion_order() {
        let mut s = mem();
        let mut r = rec("a");
        r.flavors = ["b", "a"]
            .map(|f| Flavor {
                item: 0,
                format: f.into(),
                data: vec![],
            })
            .into();
        let (Upsert::Added(id), _) = s.insert_or_merge(&r, 1, 500).unwrap() else {
            panic!()
        };
        let got: Vec<String> = s
            .flavors(id)
            .unwrap()
            .into_iter()
            .map(|f| f.format)
            .collect();
        assert_eq!(got, ["b", "a"]);
    }
    #[test]
    fn ids_are_not_reused() {
        let mut s = mem();
        let (Upsert::Added(a), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        s.soft_delete(&[a], 1).unwrap();
        s.purge_if_deleted_at(a, 1).unwrap();
        let (Upsert::Added(b), _) = s.insert_or_merge(&rec("b"), 2, 500).unwrap() else {
            panic!()
        };
        assert!(b > a, "{b} <= {a}");
    }

    #[test]
    fn three_external_copies_count_two_uses() {
        // AC-M11-02 口径：首次复制生成记录不计使用，第 4 次外部复制才进入“常用”
        let mut s = mem();
        for t in 1..=3 {
            s.insert_or_merge(&rec("a"), t, 500).unwrap();
        }
        assert_eq!(s.list_summaries().unwrap()[0].uses, 2);
        s.insert_or_merge(&rec("a"), 4, 500).unwrap();
        assert_eq!(s.list_summaries().unwrap()[0].uses, 3);
    }

    /// 拼接写回（M09 规则 8）：各源记录的使用时间取写剪切板之前再早 1 ms，监听器在写之后入库的拼接结果
    /// 不论先入库还是先记使用，都排在最前
    #[test]
    fn collage_record_first_whichever_runs_first() {
        for bump_first in [false, true] {
            let mut s = mem();
            let (Upsert::Added(a), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
                panic!()
            };
            let (Upsert::Added(b), _) = s.insert_or_merge(&rec("b"), 2, 500).unwrap() else {
                panic!()
            };
            // 写剪切板前的时刻
            let t = 1000;
            let bump = |s: &Store| {
                s.bump_use(a, true, t - 1).unwrap();
                s.bump_use(b, true, t - 1).unwrap();
            };
            if bump_first {
                bump(&s);
            }
            // 监听器入库的时间不早于写剪切板
            let (Upsert::Added(c), _) = s.insert_or_merge(&rec("collage"), t, 500).unwrap() else {
                panic!()
            };
            if !bump_first {
                bump(&s);
            }
            let l = s.list_summaries().unwrap();
            assert_eq!(l.iter().map(|r| r.id).collect::<Vec<_>>(), [c, b, a]);
        }
    }

    #[test]
    fn bump_use_moves_history_including_favorites_when_enabled() {
        let mut s = mem();
        let (Upsert::Added(a), _) = s.insert_or_merge(&rec("a"), 1, 500).unwrap() else {
            panic!()
        };
        s.insert_or_merge(&rec("b"), 2, 500).unwrap();
        // AC-M09-08：关闭“复制后移到顶部”，次数 +1 但位置不变
        s.bump_use(a, false, 9).unwrap();
        let l = s.list_summaries().unwrap();
        assert_eq!((l[1].id, l[1].uses, l[1].copied_at), (a, 1, 1));
        // M09 规则 5：开启时回到最前
        s.bump_use(a, true, 10).unwrap();
        let l = s.list_summaries().unwrap();
        assert_eq!((l[0].id, l[0].uses, l[0].copied_at), (a, 2, 10));
        // 加入常用不影响复制后的排序
        s.set_favorite(a, true).unwrap();
        s.bump_use(a, true, 20).unwrap();
        let l = s.list_summaries().unwrap();
        assert_eq!((l[0].id, l[0].uses, l[0].copied_at), (a, 3, 20));
    }

    #[test]
    fn set_ocr_appends_lowercased_text_to_search_text() {
        let mut s = mem();
        let id = added(&mut s, &rec_image(1), 1);
        assert!(s.set_ocr(id, ocr_state::TEXT, Some("Q3 季度预算")).unwrap());
        assert_eq!(ids(&s, "季度预算"), [id]);
        assert_eq!(ids(&s, "q3"), [id]);
        let d = s.detail(id).unwrap().unwrap();
        assert_eq!(
            (d.summary.ocr_state, d.ocr_text.as_deref()),
            (ocr_state::TEXT, Some("Q3 季度预算"))
        );

        let other = added(&mut s, &rec_image(2), 2);
        let before: String = s
            .conn
            .query_row(
                "SELECT search_text FROM records WHERE id = ?1",
                [other],
                |r| r.get(0),
            )
            .unwrap();
        assert!(s.set_ocr(other, ocr_state::EMPTY, Some("ignored")).unwrap());
        let after: String = s
            .conn
            .query_row(
                "SELECT search_text FROM records WHERE id = ?1",
                [other],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(before, after);
        let d = s.detail(other).unwrap().unwrap();
        assert_eq!((d.summary.ocr_state, d.ocr_text), (ocr_state::EMPTY, None));

        s.soft_delete(&[other], 3).unwrap();
        assert!(!s.set_ocr(other, ocr_state::TEXT, Some("x")).unwrap());
    }

    #[test]
    fn set_ocr_replaces_old_search_and_pinyin() {
        let mut s = mem();
        let id = added(&mut s, &rec_image(1), 1);
        s.set_ocr(id, ocr_state::TEXT, Some("OldWord 预算"))
            .unwrap();
        s.set_qr(id, &[qr_at("QR-Link", 0., 0.)]).unwrap();
        s.set_translation_pair(id, "OldWord Budget", "en", "system", Some("zh-Hans"))
            .unwrap();
        assert!(!s.set_ocr(id, ocr_state::FAILED, None).unwrap());
        assert_eq!(
            s.set_ocr_result(id, ocr_state::TEXT, Some("OldWord 预算"))
                .unwrap(),
            Some(false)
        );
        let saved = s.stored_translation(id).unwrap().unwrap();
        assert_eq!(saved.text, "OldWord Budget");
        assert_eq!(saved.lang.as_deref(), Some("en"));
        assert_eq!(saved.source.as_deref(), Some("zh-Hans"));
        assert_eq!(saved.engine.as_deref(), Some("system"));
        assert_eq!(ids(&s, "oldword"), [id]);
        assert_eq!(
            s.set_ocr_result(id, ocr_state::TEXT, Some("NewWord 会议"))
                .unwrap(),
            Some(true)
        );
        assert!(s.stored_translation(id).unwrap().is_none());
        assert_eq!(s.detail(id).unwrap().unwrap().translation_source, None);
        assert_eq!(ids(&s, "qr-link"), [id]);
        assert!(ids(&s, "oldword").is_empty());
        assert!(ids(&s, "yusuan").is_empty());
        assert_eq!(ids(&s, "newword"), [id]);
        assert_eq!(ids(&s, "huiyi"), [id]);
    }

    #[test]
    fn set_ocr_twice_appends_search_text_once() {
        let mut s = mem();
        let id = added(&mut s, &rec_image(1), 1);
        for _ in 0..2 {
            assert!(s.set_ocr(id, ocr_state::TEXT, Some("xyzocr")).unwrap());
        }
        let st: String = s
            .conn
            .query_row("SELECT search_text FROM records WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(st.matches("xyzocr").count(), 1);
    }

    #[test]
    fn search_options_rank_and_filter() {
        let mut s = mem();
        for (i, t) in [
            "js",
            "JS Guide",
            "node.js",
            "技术",
            "会议",
            "Café",
            "Cafe\u{301}",
        ]
        .iter()
        .enumerate()
        {
            added(&mut s, &rec(t), i as i64);
        }
        let run = |q, options| {
            s.search_with_options(q, options)
                .unwrap()
                .into_iter()
                .map(|h| (h.id, h.rank))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            run("js", Default::default()),
            [(4, 3), (3, 2), (2, 1), (1, 0)]
        );
        let off = SearchOptions {
            pinyin: PinyinMode::Off,
            ..Default::default()
        };
        assert_eq!(run("js", off), [(3, 2), (2, 1), (1, 0)]);
        assert!(run("huiyi", off).is_empty());
        assert_eq!(
            run(
                "js",
                SearchOptions {
                    match_case: true,
                    ..off
                }
            ),
            [(3, 2), (1, 0)]
        );
        assert_eq!(run("cafe", off), [(7, 1)]);
        let fold = SearchOptions {
            fold_accents: true,
            ..off
        };
        assert_eq!(run("cafe", fold), [(7, 0), (6, 0)]);
        assert_eq!(run("café", fold), [(7, 0), (6, 0)]);
        assert_eq!(run("huiyi", Default::default()), [(5, 3)]);
    }

    #[test]
    fn upgrade_v14_preserves_original_and_unknown_translation_source() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for sql in &MIGRATIONS[..14] {
            old.execute_batch(sql).unwrap();
        }
        old.pragma_update(None, "user_version", 14).unwrap();
        old.execute("INSERT INTO records(hash,kind,title,size,copied_at,search_text,search_original,translation) VALUES (x'01','file','old.pdf',1,1,'abc','AbC','旧译文')", []).unwrap();
        let id = old.last_insert_rowid();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let d = s.detail(id).unwrap().unwrap();
        assert_eq!(d.translation.as_deref(), Some("旧译文"));
        assert_eq!(d.translation_source, None);
        assert_eq!(
            s.conn
                .query_row("SELECT search_original FROM records", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "AbC"
        );
    }

    #[test]
    fn recapture_clears_empty_text_but_preserves_unreadable_text() {
        let path = tmp().with_extension("txt");
        let mut s = mem();
        let read = || {
            capture::build_record_with(
                Snapshot {
                    file_paths: vec![path.clone()],
                    ..Default::default()
                },
                Kind::File,
                1,
                true,
            )
        };
        std::fs::write(&path, "Budget 预算").unwrap();
        let id = added(&mut s, &read(), 1);
        std::fs::remove_file(&path).unwrap();
        s.insert_or_merge(&read(), 2, 500).unwrap();
        assert_eq!(ids(&s, "budget"), [id]);
        assert_eq!(ids(&s, "yusuan"), [id]);
        std::fs::write(&path, "  ").unwrap();
        s.insert_or_merge(&read(), 3, 500).unwrap();
        assert!(ids(&s, "budget").is_empty());
        assert!(ids(&s, "yusuan").is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn partial_pdf_capture_indexes_readable_text_only_on_first_capture() {
        let mut s = mem();
        let settings = crate::Settings {
            search_file_text: true,
            ..Default::default()
        };
        let snap = |word: &str| Snapshot {
            file_paths: vec!["locked.pdf".into(), "readable.pdf".into()],
            file_texts: vec![format!("{word} {}", "x".repeat(capture::FILE_TEXT_BYTES))],
            file_texts_failed: true,
            ..Default::default()
        };
        let capture::Outcome::Added(id, _) =
            capture::process(snap("Previous"), &settings, false, &mut s, 1).unwrap()
        else {
            panic!("expected initial file record");
        };
        assert_eq!(ids(&s, "previous"), [id]);
        capture::process(snap("Replacement"), &settings, false, &mut s, 2).unwrap();
        assert_eq!(ids(&s, "previous"), [id]);
        assert!(ids(&s, "replacement").is_empty());
    }

    #[test]
    fn recapture_replaces_only_complete_authorized_file_text() {
        let path = tmp().with_extension("txt");
        let mut s = mem();
        let capture = |s: &mut Store, enabled, pdf: Option<&str>| {
            let snap = Snapshot {
                file_paths: vec![path.clone(), "invoice.pdf".into()],
                file_texts: pdf.into_iter().map(String::from).collect(),
                ..Default::default()
            };
            let settings = crate::Settings {
                search_file_text: enabled,
                ..Default::default()
            };
            capture::process(snap, &settings, false, s, 1).unwrap()
        };
        std::fs::write(&path, "NotesOld").unwrap();
        let capture::Outcome::Added(id, _) = capture(&mut s, true, Some("InvoiceOld")) else {
            panic!("expected initial file record");
        };
        std::fs::write(&path, "NotesNew").unwrap();
        capture(&mut s, false, None);
        assert_eq!(ids(&s, "notesold"), [id]);
        #[cfg(target_os = "macos")]
        {
            capture(&mut s, true, None);
            assert_eq!(ids(&s, "invoiceold"), [id]);
        }
        capture(&mut s, true, Some("InvoiceNew"));
        assert_eq!(ids(&s, "notesnew"), [id]);
        assert_eq!(ids(&s, "invoicenew"), [id]);
        assert!(ids(&s, "invoiceold").is_empty());
        std::fs::remove_file(&path).unwrap();
        capture(&mut s, true, Some("InvoiceNew"));
        assert_eq!(ids(&s, "notesnew"), [id]);
        std::fs::write(&path, "").unwrap();
        capture(&mut s, true, Some(""));
        assert!(ids(&s, "notesnew").is_empty());
        assert!(ids(&s, "invoicenew").is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn search_old_files_need_an_authorized_recapture() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for sql in &MIGRATIONS[..13] {
            old.execute_batch(sql).unwrap();
        }
        old.pragma_update(None, "user_version", 13).unwrap();
        let file = capture::build_record_with(
            Snapshot {
                file_paths: vec!["old.pdf".into()],
                file_texts: vec!["FileBody".into()],
                ..Default::default()
            },
            Kind::File,
            0,
            true,
        );
        old.execute("INSERT INTO records(hash,kind,title,paths,size,copied_at,search_text,py_text) VALUES (?1,'file','old.pdf','[\"old.pdf\"]',1,1,?2,'')",
            params![&file.hash[..], file.search_text]).unwrap();
        let id = old.last_insert_rowid();
        drop(old);
        let mut s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let opts = SearchOptions {
            match_case: true,
            ..Default::default()
        };
        assert_eq!(ids(&s, "filebody"), [id]);
        for q in ["filebody", "FileBody"] {
            assert!(s.search_with_options(q, opts).unwrap().is_empty());
        }
        s.insert_or_merge(&file, 2, 500).unwrap();
        assert_eq!(s.search_with_options("FileBody", opts).unwrap().len(), 1);
        let mut edited = file;
        edited.search_original = Some("NewBody 预算".into());
        s.insert_or_merge(&edited, 3, 500).unwrap();
        assert!(ids(&s, "filebody").is_empty());
        assert_eq!(ids(&s, "newbody"), [id]);
        assert_eq!(ids(&s, "yusuan"), [id]);
        assert_eq!(s.search_with_options("NewBody", opts).unwrap().len(), 1);
        assert!(s.search_with_options("newbody", opts).unwrap().is_empty());
    }

    #[test]
    fn search_app_suggestions_respect_options() {
        let opts = SearchOptions {
            match_case: true,
            fold_accents: true,
            pinyin: PinyinMode::Off,
        };
        assert!(!opts.name_matches("技术", "js"));
        assert!(!opts.name_matches("Café", "cafe"));
        assert!(opts.name_matches("Café", "Cafe"));
    }

    #[test]
    fn search_case_checks_original_fields() {
        let mut s = mem();
        let img = added(&mut s, &rec_image(4), 1);
        s.set_ocr(img, ocr_state::TEXT, Some("Café OCR")).unwrap();
        s.set_qr(img, &[qr_at("QrText", 0., 0.)]).unwrap();
        let sn = s
            .create_snippet("name", "SnippetBody", &SnippetMeta::default(), 2)
            .unwrap();
        let file = added(
            &mut s,
            &capture::build_record_with(
                Snapshot {
                    file_paths: vec!["example.pdf".into()],
                    file_texts: vec!["FileBody".into()],
                    source: Some(crate::AppInfo {
                        id: "id".into(),
                        name: "SourceApp".into(),
                    }),
                    ..Default::default()
                },
                Kind::File,
                0,
                true,
            ),
            3,
        );
        let opts = SearchOptions {
            match_case: true,
            fold_accents: true,
            pinyin: PinyinMode::Off,
        };
        for (q, id) in [
            ("Cafe", img),
            ("QrText", img),
            ("SnippetBody", sn),
            ("FileBody", file),
            ("SourceApp", file),
        ] {
            let hits = s.search_with_options(q, opts).unwrap();
            assert_eq!(hits.iter().map(|h| h.id).collect::<Vec<_>>(), [id], "{q}");
            assert!(
                s.search_with_options(&q.to_lowercase(), opts)
                    .unwrap()
                    .is_empty(),
                "{q}"
            );
            if q == "Cafe" {
                assert_eq!(hits[0].snippet.as_deref(), Some("Café OCR"));
            }
            if q == "QrText" {
                assert!(hits[0].qr);
            }
        }
    }

    #[test]
    fn search_by_pinyin_and_initials() {
        let mut s = mem();
        let meeting = added(&mut s, &rec("周四下午会议纪要"), 1);
        let bank = added(&mut s, &rec("招商银行 6225"), 2);
        let en = added(&mut s, &rec("budget"), 3);
        assert_eq!(ids(&s, "huiyi"), [meeting]);
        assert_eq!(ids(&s, "hy"), [meeting]);
        assert_eq!(ids(&s, "yinhang"), [bank]);
        assert_eq!(ids(&s, "budget"), [en]);
    }

    #[test]
    fn search_pinyin_is_case_insensitive() {
        let mut s = mem();
        let meeting = added(&mut s, &rec("周四下午会议纪要"), 1);
        assert_eq!(ids(&s, "HuiYi"), [meeting]);
    }

    #[test]
    fn pinyin_query_keeps_literal_hits() {
        let mut s = mem();
        let literal = added(&mut s, &rec("js 工具函数"), 1);
        let py = added(&mut s, &rec("技术方案"), 2);
        added(&mut s, &rec("周报\n本周进展\n技术债清理"), 3);
        assert_eq!(ids(&s, "js"), [py, literal]);
    }

    #[test]
    fn two_letter_pinyin_matches_title_initials_only() {
        let mut s = mem();
        let title = added(&mut s, &rec("周四会议纪要\n地点：三楼"), 1);
        added(&mut s, &rec("周报\n本周进展\n下周会议安排"), 2);
        assert_eq!(ids(&s, "hy"), [title]);
        let h = s.search_hits("hy").unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].mark.as_deref(), Some("会议"));
        assert_eq!(h[0].snippet, None);
    }

    #[test]
    fn search_full_pinyin_across_polyphones() {
        let mut s = mem();
        let bank = added(&mut s, &rec("招商银行 6225 8888"), 1);
        assert_eq!(ids(&s, "zhaoshangyinhang"), [bank]);
    }

    #[test]
    fn search_rejects_mid_syllable() {
        let mut s = mem();
        let sh = added(&mut s, &rec("上海"), 1);
        added(&mut s, &rec("北京"), 2);
        assert!(ids(&s, "hang").is_empty());
        assert!(ids(&s, "ing").is_empty());
        assert_eq!(ids(&s, "shanghai"), [sh]);
    }

    #[test]
    fn mark_only_when_title_matches() {
        let mut s = mem();
        let trip = added(&mut s, &rec("行程\n下午去银行办卡"), 1);
        let bank = added(&mut s, &rec("招商银行 6225"), 2);
        // 标题“乐行”按 find 能找到 yuehang，但标题自身的索引不满足，命中来自正文“越航”，不该高亮
        let body = added(&mut s, &rec("乐行\n越航"), 3);
        let h = s.search_hits("yuehang").unwrap();
        assert_eq!(h.iter().find(|x| x.id == body).unwrap().mark, None);
        let h = s.search_hits("yinhang").unwrap();
        let get = |id| h.iter().find(|x| x.id == id).unwrap();
        assert_eq!(get(trip).mark, None);
        assert_eq!(get(bank).mark.as_deref(), Some("银行"));
    }

    #[test]
    fn search_hits_marks_matched_han() {
        let mut s = mem();
        let han = added(&mut s, &rec("周四会议纪要"), 1);
        let lit = added(&mut s, &rec("huiyi notes"), 2);
        let img = added(&mut s, &rec_image(1), 3);
        s.set_ocr(img, ocr_state::TEXT, Some("会议号：482 913 776"))
            .unwrap();
        let h = s.search_hits("huiyi").unwrap();
        let get = |id| h.iter().find(|x| x.id == id).unwrap();
        assert_eq!(get(han).mark.as_deref(), Some("会议"));
        assert_eq!(get(han).snippet, None);
        assert_eq!(get(lit).mark, None);
        let h = s.search_hits("huiyihao").unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].mark.as_deref(), Some("会议号"));
        assert!(h[0].snippet.as_deref().unwrap().contains("会议号"));
        // 非拼音查询：mark 恒为 None
        assert!(
            s.search_hits("会议")
                .unwrap()
                .iter()
                .all(|x| x.mark.is_none())
        );
    }

    #[test]
    fn search_hits_returns_snippet_only_for_ocr_matches() {
        let mut s = mem();
        let titled = added(&mut s, &rec("预算报告"), 1);
        let img = added(&mut s, &rec_image(1), 2);
        s.set_ocr(
            img,
            ocr_state::TEXT,
            Some("第一行说明文字很长很长很长 Q3 季度预算 2026 年度计划与执行情况汇总"),
        )
        .unwrap();
        let short = added(&mut s, &rec_image(2), 3);
        s.set_ocr(short, ocr_state::TEXT, Some("预算")).unwrap();
        let hits: Vec<(i64, Option<String>)> = s
            .search_hits("预算")
            .unwrap()
            .into_iter()
            .map(|h| (h.id, h.snippet))
            .collect();
        assert_eq!(
            hits,
            [
                (short, Some("预算".into())),
                (
                    img,
                    Some("…很长很长很长 Q3 季度预算 2026 年度计划与执…".into())
                ),
                (titled, None),
            ]
        );
        // 大小写不敏感，片段保留原文大小写
        assert_eq!(
            s.search_hits("q3").unwrap()[0].snippet.as_deref(),
            Some("…行说明文字很长很长很长 Q3 季度预算 2026 年…")
        );
    }

    #[test]
    fn ocr_pending_ids_orders_recent_first_and_filters_kind() {
        let mut s = mem();
        let a = added(&mut s, &rec_image(1), 1);
        let b = added(&mut s, &rec_image(2), 2);
        let c = added(&mut s, &rec_image(3), 3);
        added(&mut s, &rec("text"), 4);
        let p = ocr_state::PENDING;
        assert_eq!(s.ocr_pending_ids(&[p], 10).unwrap(), [c, b, a]);
        assert_eq!(s.ocr_pending_ids(&[p], 1).unwrap(), [c]);
        s.set_ocr(a, ocr_state::FAILED, None).unwrap();
        s.set_ocr(b, ocr_state::TEXT, Some("x")).unwrap();
        s.soft_delete(&[c], 5).unwrap();
        assert!(s.ocr_pending_ids(&[p], 10).unwrap().is_empty());
        assert_eq!(s.ocr_pending_ids(&[p, ocr_state::FAILED], 10).unwrap(), [a]);
        // a 失败、b 有文字：都算已处理
        assert_eq!(s.ocr_progress().unwrap(), (2, 2));
    }

    #[test]
    fn ocr_pending_includes_file_records_that_contain_images() {
        let mut s = mem();
        let mixed = added(&mut s, &rec_files(&["/d/报告.pdf", "/d/图.JPG"]), 1);
        added(&mut s, &rec_files(&["/d/报告.pdf", "/d/数据.csv"]), 2);
        added(&mut s, &rec_files(&["/v/a.mp4"]), 3);
        let img = added(&mut s, &rec_image(1), 4);
        let p = ocr_state::PENDING;
        assert_eq!(s.ocr_pending_ids(&[p], 10).unwrap(), [img, mixed]);
        assert_eq!(s.ocr_progress().unwrap(), (0, 2));
    }

    #[test]
    fn set_ocr_many_changes_only_live_pending_rows() {
        let mut s = mem();
        let a = added(&mut s, &rec_image(1), 1);
        let b = added(&mut s, &rec_image(2), 2);
        let c = added(&mut s, &rec_image(3), 3);
        let d = added(&mut s, &rec_image(4), 4);
        s.set_ocr(b, ocr_state::TEXT, Some("x")).unwrap();
        s.soft_delete(&[c], 5).unwrap();
        assert!(s.set_ocr_many(&[], ocr_state::SKIPPED).unwrap().is_empty());
        let mut changed = s.set_ocr_many(&[a, b, c, d], ocr_state::SKIPPED).unwrap();
        changed.sort_unstable();
        assert_eq!(changed, [a, d]);
        assert_eq!(s.ocr_state(a).unwrap(), Some(ocr_state::SKIPPED));
        assert_eq!(s.ocr_state(b).unwrap(), Some(ocr_state::TEXT));
        assert_eq!(s.ocr_progress().unwrap(), (3, 3));
    }

    #[test]
    fn ocr_state_reads_live_rows_only() {
        let mut s = mem();
        let a = added(&mut s, &rec_image(1), 1);
        assert_eq!(s.ocr_state(a).unwrap(), Some(ocr_state::PENDING));
        s.set_ocr(a, ocr_state::FAILED, None).unwrap();
        assert_eq!(s.ocr_state(a).unwrap(), Some(ocr_state::FAILED));
        s.soft_delete(&[a], 2).unwrap();
        assert_eq!(s.ocr_state(a).unwrap(), None);
        assert_eq!(s.ocr_state(a + 100).unwrap(), None);
    }

    // ---- 阶段 14：片段（M25 规则 10）----

    fn text_snap(t: &str) -> Snapshot {
        Snapshot {
            text: Some(t.into()),
            ..Default::default()
        }
    }

    #[test]
    fn migrates_v6_to_snippet_column() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..6] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 6).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text, py_text) VALUES
               (x'06', 'text', '旧记录', 'x', 1, 1, '旧记录', '')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let id = s.list_summaries().unwrap()[0].id;
        let nulls: i64 = s
            .conn
            .query_row(
                "SELECT count(*) FROM records WHERE snippet_body IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(nulls, 1);
        assert_eq!(s.summary(id).unwrap().unwrap().snippet_body, None);
    }

    #[test]
    fn migrates_v7_to_translation_columns() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..7] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 7).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text, py_text) VALUES
               (x'07', 'text', '旧记录', 'x', 1, 1, '旧记录', '')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let id = s.list_summaries().unwrap()[0].id;
        let d = s.detail(id).unwrap().unwrap();
        assert_eq!((d.translation, d.translation_lang), (None, None));
    }

    fn new_meme(name: &str, search: &str) -> NewMeme {
        NewMeme {
            file: "1.gif".into(),
            info: MemeInfo {
                source: "ai".into(),
                name: name.into(),
                style: Some("q".into()),
                gif: true,
                set: None,
            },
            search: search.into(),
            scene: r#"{"k":1}"#.into(),
            width: 10,
            height: 20,
            bytes: 7,
        }
    }

    #[test]
    fn migrate_adds_meme_column() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..9] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 9).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text, py_text) VALUES
               (x'09', 'text', '旧记录', 'x', 1, 1, '旧记录', '')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let id = s.list_summaries().unwrap()[0].id;
        assert_eq!(s.summary(id).unwrap().unwrap().meme, None);
        assert_eq!(s.meme_scene(id).unwrap(), None);
    }

    #[test]
    fn memes_survive_cleanup() {
        let mut s = mem();
        let a = s.add_meme(new_meme("甲", "甲"), 0).unwrap();
        let b = s.add_meme(new_meme("乙", "乙"), 0).unwrap();
        added(&mut s, &rec("h"), 1);
        assert_eq!(s.count_clearable().unwrap(), 1);
        assert_eq!(s.prune_preview(Some(1), 1, 10 * DAY_MS).unwrap(), 1);
        assert!(
            s.prune_retention(Some(1), 10 * DAY_MS)
                .unwrap()
                .iter()
                .all(|&i| i != a && i != b)
        );
        assert!(
            s.prune_capacity(0)
                .unwrap()
                .iter()
                .all(|&i| i != a && i != b)
        );
        s.clear_history().unwrap();
        assert!(s.live_summary(a).unwrap().is_some() && s.live_summary(b).unwrap().is_some());
        assert_eq!(s.meme_bytes().unwrap(), (2, 14));
    }

    #[test]
    fn meme_search_by_name_and_pinyin() {
        let mut s = mem();
        let id = s
            .add_meme(new_meme("无语", "无语 我谢谢你 Q 版贴纸"), 0)
            .unwrap();
        added(&mut s, &rec("other"), 1);
        for q in ["wy", "谢谢"] {
            let hits: Vec<i64> = s.search_hits(q).unwrap().iter().map(|h| h.id).collect();
            assert_eq!(hits, vec![id], "{q}");
        }
    }

    #[test]
    fn purge_meme_deletes_its_file() {
        let mut s = mem();
        let dir = s.dir.clone();
        std::fs::create_dir_all(dir.join("memes")).unwrap();
        let inside = dir.join("memes").join("1.gif");
        std::fs::write(&inside, b"g").unwrap();
        let outside = dir.join("images").join("keep.gif");
        std::fs::write(&outside, b"g").unwrap();
        let a = s.add_meme(new_meme("甲", "甲"), 0).unwrap();
        let mut m = new_meme("乙", "乙");
        m.file = "../images/keep.gif".into();
        let b = s.add_meme(m, 0).unwrap();
        s.soft_delete(&[a, b], 5).unwrap();
        assert!(s.purge_if_deleted_at(a, 5).unwrap());
        assert!(!inside.exists());
        s.purge_all_soft_deleted().unwrap();
        assert!(outside.exists());
    }

    /// 数据目录换了（整个搬走）：表情包照样能预览、能删掉文件；早先存了绝对路径、没存文件名的行也一样
    #[test]
    fn meme_file_follows_data_dir() {
        let a = tmp();
        let mut s = Store::open(&a).unwrap();
        let id = s.add_meme(new_meme("甲", "甲"), 0).unwrap();
        // 早先的写法：paths 里是旧数据目录下的绝对路径，meme JSON 里没有 file
        let old_abs =
            serde_json::to_string(&[a.join("memes").join("2.png").display().to_string()]).unwrap();
        s.conn
            .execute(
                "INSERT INTO records(hash, kind, title, paths, size, search_text, copied_at, pinned, meme)
                 VALUES (x'02', 'image', '乙', ?1, 1, '', 0, 1, '{\"info\":{\"source\":\"final\",\"name\":\"乙\",\"style\":null},\"scene\":\"\"}')",
                [old_abs],
            )
            .unwrap();
        let old = s.conn.last_insert_rowid();
        drop(s);
        let b = tmp();
        std::fs::rename(&a, &b).unwrap();
        for f in ["1.gif", "2.png"] {
            std::fs::write(b.join("memes").join(f), b"g").unwrap();
        }
        let mut s = Store::open(&b).unwrap();
        for (id, f) in [(id, "1.gif"), (old, "2.png")] {
            let d = s.detail(id).unwrap().unwrap();
            assert_eq!(d.files.len(), 1);
            assert_eq!(
                d.files[0].path,
                b.join("memes").join(f).display().to_string()
            );
            assert!(d.files[0].exists);
        }
        // 不再存剪切板格式：粘贴时现拼
        assert!(s.flavors(id).unwrap().is_empty());
        s.soft_delete(&[id, old], 5).unwrap();
        s.purge_all_soft_deleted().unwrap();
        assert!(!b.join("memes").join("1.gif").exists());
        assert!(!b.join("memes").join("2.png").exists());
    }

    #[test]
    fn summary_carries_meme_info() {
        let mut s = mem();
        let id = s.add_meme(new_meme("无语", "无语"), 0).unwrap();
        let sum = &s.list_summaries().unwrap()[0];
        assert_eq!(
            sum.meme,
            Some(MemeInfo {
                source: "ai".into(),
                name: "无语".into(),
                style: Some("q".into()),
                gif: true,
                set: None
            })
        );
        assert_eq!(sum.favorite_override, None);
        assert!(s.set_favorite(id, true).is_err());
        assert_eq!(s.meme_scene(id).unwrap().as_deref(), Some(r#"{"k":1}"#));
    }

    #[test]
    fn ocr_skips_memes() {
        let mut s = mem();
        s.add_meme(new_meme("甲", "甲"), 0).unwrap();
        let states = [ocr_state::PENDING, ocr_state::SKIPPED];
        assert!(s.ocr_pending_ids(&states, 10).unwrap().is_empty());
        assert_eq!(s.ocr_progress().unwrap(), (0, 0));
    }

    #[test]
    fn latest_live_id_skips_memes() {
        let mut s = mem();
        let a = added(&mut s, &rec("h"), 1);
        let m = s.add_meme(new_meme("甲", "甲"), 99).unwrap();
        assert_eq!(s.latest_live_id().unwrap(), Some(a));
        assert!(
            s.save_snippet(m, "n", &SnippetMeta::default(), 100)
                .is_err()
        );
    }

    #[test]
    fn bump_use_updates_meme_last_used() {
        let mut s = mem();
        let id = s.add_meme(new_meme("甲", "甲"), 100).unwrap();
        s.bump_use(id, false, 900).unwrap();
        let sum = s.summary(id).unwrap().unwrap();
        assert_eq!((sum.uses, sum.copied_at), (1, 900));
    }

    #[test]
    fn migrates_v8_to_translation_engine() {
        let dir = tmp();
        make_dirs(&dir).unwrap();
        let old = Connection::open(dir.join("xpaste.db")).unwrap();
        for m in &MIGRATIONS[..8] {
            old.execute_batch(m).unwrap();
        }
        old.pragma_update(None, "user_version", 8).unwrap();
        old.execute(
            "INSERT INTO records (hash, kind, title, text, copied_at, size, search_text, py_text) VALUES
               (x'08', 'text', '旧记录', 'x', 1, 1, '旧记录', '')",
            [],
        )
        .unwrap();
        drop(old);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.schema_version().unwrap(), 16);
        let id = s.list_summaries().unwrap()[0].id;
        assert_eq!(s.detail(id).unwrap().unwrap().translation_engine, None);
    }

    #[test]
    fn engine_cleared_with_translation() {
        let mut s = mem();
        let sid = s
            .create_snippet("n", "hi", &SnippetMeta::default(), 1)
            .unwrap();
        s.set_translation_pair(sid, "你好", "zh-Hans", "system", Some("en"))
            .unwrap();
        let d = s.detail(sid).unwrap().unwrap();
        assert_eq!(d.translation_engine.as_deref(), Some("system"));
        assert_eq!(d.translation_source.as_deref(), Some("en"));
        s.update_snippet(sid, "n", Some("bye"), &SnippetMeta::default())
            .unwrap();
        let d = s.detail(sid).unwrap().unwrap();
        assert_eq!(
            (
                d.translation,
                d.translation_lang,
                d.translation_engine,
                d.translation_source
            ),
            (None, None, None, None)
        );

        let id = added(&mut s, &rec_image(1), 2);
        s.set_ocr(id, ocr_state::TEXT, Some("Error")).unwrap();
        s.set_translation(id, "错误", "zh-Hans", "openai:m")
            .unwrap();
        s.set_ocr(id, ocr_state::TEXT, Some("Other")).unwrap();
        let d = s.detail(id).unwrap().unwrap();
        assert_eq!(
            (
                d.translation,
                d.translation_lang,
                d.translation_engine,
                d.translation_source
            ),
            (None, None, None, None)
        );
    }

    #[test]
    fn translation_roundtrip_and_invalidation() {
        let mut s = mem();
        let id = added(&mut s, &rec("hello"), 1);
        assert_eq!(s.translate_source(id).unwrap().as_deref(), Some("hello"));
        assert!(s.set_translation(id, "你好", "zh-Hans", "system").unwrap());
        let d = s.detail(id).unwrap().unwrap();
        assert_eq!(
            (d.translation.as_deref(), d.translation_lang.as_deref()),
            (Some("你好"), Some("zh-Hans"))
        );
        assert_eq!(
            s.stored_translation(id).unwrap(),
            Some(StoredTranslation {
                text: "你好".into(),
                source: None,
                lang: Some("zh-Hans".into()),
                engine: Some("system".into())
            })
        );
        assert_eq!(s.stored_translation(id + 100).unwrap(), None);
        // 片段改内容会清掉译文；只改名不清
        let sid = s
            .create_snippet("n", "hi", &SnippetMeta::default(), 2)
            .unwrap();
        s.set_translation(sid, "嗨", "zh-Hans", "system").unwrap();
        s.update_snippet(sid, "m", None, &SnippetMeta::default())
            .unwrap();
        assert!(s.detail(sid).unwrap().unwrap().translation.is_some());
        s.update_snippet(sid, "m", Some("bye"), &SnippetMeta::default())
            .unwrap();
        let d = s.detail(sid).unwrap().unwrap();
        assert_eq!((d.translation, d.translation_lang), (None, None));
    }

    #[test]
    fn ocr_text_change_clears_translation_and_source_follows_ocr() {
        let mut s = mem();
        let id = added(&mut s, &rec_image(1), 1);
        assert_eq!(s.translate_source(id).unwrap(), None);
        assert!(s.set_ocr(id, ocr_state::TEXT, Some("Error")).unwrap());
        assert_eq!(s.translate_source(id).unwrap().as_deref(), Some("Error"));
        s.set_translation(id, "错误", "zh-Hans", "system").unwrap();
        s.set_ocr(id, ocr_state::TEXT, Some("Other")).unwrap();
        assert_eq!(s.detail(id).unwrap().unwrap().translation, None);
    }

    #[test]
    fn deleted_record_is_not_translatable() {
        let mut s = mem();
        let id = added(&mut s, &rec("hello"), 1);
        s.soft_delete(&[id], 5).unwrap();
        assert_eq!(s.translate_source(id).unwrap(), None);
        assert!(!s.set_translation(id, "你好", "zh-Hans", "system").unwrap());
    }

    /// 带真实 flavor 的图片记录：内联 flavor + 大 blob flavor。
    fn rec_image_flavors(seed: u8) -> NewRecord {
        let big = Flavor {
            item: 1,
            format: "big".into(),
            data: vec![seed; INLINE_MAX + 1],
        };
        rec_of(Snapshot {
            bitmap: Some(vec![0x89, b'P', b'N', b'G', seed]),
            flavors: vec![text_flavor("hi"), big],
            ..Default::default()
        })
    }
    #[test]
    fn save_snippet_copies_row_flavors_and_files() {
        let mut s = Store::open(&tmp()).unwrap();
        let src = added(&mut s, &rec_image_flavors(1), 1);
        std::fs::write(s.dir.join("thumbs").join(format!("{src}.png")), b"t").unwrap();
        let out = s
            .save_snippet(src, "收款码", &SnippetMeta::default(), 5)
            .unwrap();
        let id = out.id;
        assert!(!out.needs_thumb);
        assert!(s.dir.join("images").join(format!("{id}.png")).exists());
        assert!(s.dir.join("thumbs").join(format!("{id}.png")).exists());
        let f = s.flavors(id).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f, s.flavors(src).unwrap());
        let sum = s.summary(id).unwrap().unwrap();
        assert_eq!(
            (sum.title.as_str(), sum.snippet_body.as_deref(), sum.uses),
            ("收款码", Some("图片"), 0)
        );
    }
    #[test]
    fn save_snippet_copies_large_blobs() {
        let mut s = Store::open(&tmp()).unwrap();
        let big = "a".repeat(INLINE_MAX + 10);
        let src = added(
            &mut s,
            &rec_of(Snapshot {
                text: Some(big.clone()),
                flavors: vec![
                    text_flavor(&big),
                    Flavor {
                        item: 1,
                        format: "x".into(),
                        data: b"hi".to_vec(),
                    },
                ],
                ..Default::default()
            }),
            1,
        );
        let id = s
            .save_snippet(src, "大", &SnippetMeta::default(), 2)
            .unwrap()
            .id;
        assert!(s.dir.join("blobs").join(id.to_string()).join("0").exists());
        let f = s.flavors(id).unwrap();
        assert!(f.len() >= 2);
        assert_eq!(f, s.flavors(src).unwrap());
        let file: String = s
            .conn
            .query_row(
                "SELECT file FROM flavors WHERE record_id = ?1 AND file IS NOT NULL",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(file, format!("blobs/{id}/0"));
    }
    #[test]
    fn save_snippet_keeps_qr_and_qr_search_after_rename() {
        let mut s = mem();
        let src = added(&mut s, &rec_image(1), 1);
        s.set_qr(src, &[qr_at("https://Pay.example/q", 0.1, 0.1)])
            .unwrap();
        let id = s
            .save_snippet(src, "收款码", &SnippetMeta::default(), 2)
            .unwrap()
            .id;
        let d = s.detail(id).unwrap().unwrap();
        assert_eq!(d.summary.qr_count, 1);
        assert_eq!(d.qr, s.detail(src).unwrap().unwrap().qr);
        assert!(ids(&s, "pay.example").contains(&id));
        s.update_snippet(id, "付款", None, &SnippetMeta::default())
            .unwrap();
        assert!(ids(&s, "pay.example").contains(&id));
        assert!(ids(&s, "付款").contains(&id));
    }
    #[test]
    fn save_snippet_needs_ocr_only_for_eligible_pending() {
        let mut s = mem();
        let t = added(&mut s, &rec("文字"), 1);
        assert!(
            !s.save_snippet(t, "a", &SnippetMeta::default(), 2)
                .unwrap()
                .needs_ocr
        );
        let i = added(&mut s, &rec_image(3), 3);
        assert!(
            s.save_snippet(i, "b", &SnippetMeta::default(), 4)
                .unwrap()
                .needs_ocr
        );
    }
    #[test]
    fn snippet_survives_purge_of_source() {
        let mut s = Store::open(&tmp()).unwrap();
        let src = added(&mut s, &rec_image_flavors(1), 1);
        std::fs::write(s.dir.join("thumbs").join(format!("{src}.png")), b"t").unwrap();
        let id = s
            .save_snippet(src, "x", &SnippetMeta::default(), 2)
            .unwrap()
            .id;
        s.soft_delete(&[src], 3).unwrap();
        s.purge_all_soft_deleted().unwrap();
        assert_eq!(s.flavors(id).unwrap().len(), 2);
        assert!(s.dir.join("images").join(format!("{id}.png")).exists());
        assert!(s.dir.join("thumbs").join(format!("{id}.png")).exists());
        assert!(s.dir.join("blobs").join(id.to_string()).join("1").exists());
    }
    #[test]
    fn snippet_search_excludes_app_and_source_title() {
        let mut s = mem();
        let src = added(
            &mut s,
            &rec_of(Snapshot {
                text: Some("hello".into()),
                source: Some(AppInfo {
                    id: "wx".into(),
                    name: "微信".into(),
                }),
                ..Default::default()
            }),
            1,
        );
        let sn = s
            .save_snippet(src, "签名", &SnippetMeta::default(), 2)
            .unwrap()
            .id;
        assert_eq!(ids(&s, "微信"), vec![src]);
        assert!(ids(&s, "签名").contains(&sn));
        let shot = added(&mut s, &rec_image(2), 3);
        let sn2 = s
            .save_snippet(shot, "收款码", &SnippetMeta::default(), 4)
            .unwrap()
            .id;
        let hits = ids(&s, "截图");
        assert!(hits.contains(&shot) && !hits.contains(&sn2));
    }
    #[test]
    fn save_snippet_rejects_deleted_source() {
        let mut s = mem();
        let src = added(&mut s, &rec("x"), 1);
        s.soft_delete(&[src], 2).unwrap();
        assert!(
            s.save_snippet(src, "n", &SnippetMeta::default(), 3)
                .is_err()
        );
    }
    #[test]
    fn cleanup_paths_skip_snippets() {
        let mut s = mem();
        let sid = s
            .create_snippet("a", "b", &SnippetMeta::default(), 0)
            .unwrap();
        for i in 0..3 {
            added(&mut s, &rec(&format!("h{i}")), 1 + i);
        }
        assert_eq!(s.count_clearable().unwrap(), 3);
        assert_eq!(s.prune_preview(Some(7), 1, 30 * DAY_MS).unwrap(), 3);
        assert!(
            s.prune_retention(Some(7), 30 * DAY_MS)
                .unwrap()
                .iter()
                .all(|&i| i != sid)
        );
        for i in 0..3 {
            let r = rec(&format!("g{i}"));
            s.insert_or_merge(&r, 40 * DAY_MS, 1).unwrap();
        }
        assert!(s.prune_capacity(1).unwrap().iter().all(|&i| i != sid));
        assert!(s.clear_history().unwrap().iter().all(|&i| i != sid));
        assert!(s.live_summary(sid).unwrap().is_some());
    }
    #[test]
    fn save_snippet_rejects_snippet_source() {
        let mut s = mem();
        let sid = s
            .create_snippet("a", "b", &SnippetMeta::default(), 0)
            .unwrap();
        assert!(
            s.save_snippet(sid, "n", &SnippetMeta::default(), 1)
                .is_err()
        );
    }
    #[test]
    fn cleanup_skips_snippet_even_if_unpinned() {
        let mut s = mem();
        let sid = s
            .create_snippet("a", "b", &SnippetMeta::default(), 0)
            .unwrap();
        s.conn
            .execute("UPDATE records SET pinned = 0 WHERE id = ?1", [sid])
            .unwrap();
        assert_eq!(s.count_clearable().unwrap(), 0);
        assert_eq!(s.prune_preview(Some(7), 0, 30 * DAY_MS).unwrap(), 0);
        assert!(s.prune_retention(Some(7), 30 * DAY_MS).unwrap().is_empty());
        assert!(s.prune_capacity(0).unwrap().is_empty());
        let r = rec("h");
        let (_, removed) = s.insert_or_merge(&r, 40 * DAY_MS, 0).unwrap();
        assert!(removed.iter().all(|&i| i != sid));
        assert!(s.clear_history().unwrap().iter().all(|&i| i != sid));
        assert!(s.live_summary(sid).unwrap().is_some());
    }
    #[test]
    fn create_snippet_is_searchable_by_name_and_content_and_pinyin() {
        let mut s = mem();
        let text = "fmctl batch exec --hosts @h";
        let id = s
            .create_snippet("fmctl 批量执行", text, &SnippetMeta::default(), 1)
            .unwrap();
        let sum = s.summary(id).unwrap().unwrap();
        assert_eq!(sum.title, "fmctl 批量执行");
        assert_eq!(sum.snippet_body.as_deref(), Some(text));
        // 类型按内容识别
        assert_eq!(sum.kind, detect::kind(&text_snap(text)));
        assert_eq!(sum.favorite_override, None);
        for q in ["fmctl", "batch exec", "plzx", "piliang"] {
            assert_eq!(ids(&s, q), vec![id], "{q}");
        }
        // 名字按拼音命中时 mark 落在名字的汉字上
        assert_eq!(
            s.search_hits("plzx").unwrap()[0].mark.as_deref(),
            Some("批量执行")
        );
    }

    #[test]
    fn capture_never_merges_into_snippet() {
        let mut s = mem();
        let sid = s
            .create_snippet("签名", "此致", &SnippetMeta::default(), 1)
            .unwrap();
        let hid = added(&mut s, &rec("此致"), 2);
        assert_ne!(sid, hid);
        assert_eq!(s.summary(sid).unwrap().unwrap().uses, 0);
    }

    #[test]
    fn rename_drops_old_name_from_search() {
        let mut s = mem();
        let id = s
            .create_snippet("旧名字", "内容甲", &SnippetMeta::default(), 1)
            .unwrap();
        s.update_snippet(id, "新名字", None, &SnippetMeta::default())
            .unwrap();
        assert_eq!(ids(&s, "新名字"), vec![id]);
        assert!(ids(&s, "旧名字").is_empty());
        assert!(ids(&s, "jiuming").is_empty());
        assert_eq!(ids(&s, "内容甲"), vec![id]);
    }

    #[test]
    fn update_snippet_content_rebuilds_kind_and_flavors() {
        let mut s = mem();
        let id = s
            .create_snippet("a", "纯文字", &SnippetMeta::default(), 1)
            .unwrap();
        s.update_snippet(
            id,
            "a",
            Some("https://example.com"),
            &SnippetMeta::default(),
        )
        .unwrap();
        let sum = s.summary(id).unwrap().unwrap();
        assert_eq!(sum.kind, Kind::Link);
        assert_eq!(sum.snippet_body.as_deref(), Some("https://example.com"));
        assert_eq!(
            s.flavors(id).unwrap(),
            vec![text_flavor("https://example.com")]
        );
        assert_eq!(ids(&s, "example.com"), vec![id]);
        assert!(ids(&s, "纯文字").is_empty());
    }

    #[test]
    fn snippet_rules_reject_bad_input() {
        let msg = |e: CoreError| match e {
            CoreError::InvalidSettings(m) => m,
            other => panic!("expected InvalidSettings, got {other:?}"),
        };
        assert_eq!(msg(snippet_name("   ").unwrap_err()), "请填写名字");
        assert_eq!(
            msg(snippet_name(&"字".repeat(101)).unwrap_err()),
            "名字不能超过 100 个字"
        );
        assert_eq!(snippet_name("  名字 ").unwrap(), "名字");
        let mut s = mem();
        assert_eq!(
            msg(s
                .create_snippet("a", "  \n ", &SnippetMeta::default(), 1)
                .unwrap_err()),
            "请填写内容"
        );
        let hid = added(&mut s, &rec("历史"), 1);
        assert!(
            s.update_snippet(hid, "x", None, &SnippetMeta::default())
                .is_err()
        );
        assert!(s.is_snippet(hid).is_ok_and(|b| !b));
        let sid = s
            .create_snippet("b", "c", &SnippetMeta::default(), 3)
            .unwrap();
        assert!(s.is_snippet(sid).unwrap());
        assert!(s.set_favorite(sid, true).is_err());
    }

    #[test]
    fn snippet_text_size_limit_matches_capture() {
        let mut s = mem();
        let over = "x".repeat(capture::MAX_TEXT_BYTES + 1);
        let err = |e: CoreError| match e {
            CoreError::InvalidSettings(m) => m,
            other => panic!("expected InvalidSettings, got {other:?}"),
        };
        assert_eq!(
            err(s
                .create_snippet("a", &over, &SnippetMeta::default(), 1)
                .unwrap_err()),
            "内容不能超过 5 MB"
        );
        let id = s
            .create_snippet(
                "a",
                &over[..capture::MAX_TEXT_BYTES],
                &SnippetMeta::default(),
                1,
            )
            .unwrap();
        assert_eq!(
            err(s
                .update_snippet(id, "a", Some(&over), &SnippetMeta::default())
                .unwrap_err()),
            "内容不能超过 5 MB"
        );
    }

    #[test]
    fn editing_blob_snippet_leaves_only_new_content() {
        let mut s = mem();
        let big = "x".repeat(INLINE_MAX + 1);
        let id = s
            .create_snippet("大", &big, &SnippetMeta::default(), 1)
            .unwrap();
        let old: String = s
            .conn
            .query_row("SELECT file FROM flavors WHERE record_id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(s.dir.join(&old).exists());
        s.update_snippet(id, "大", Some("新内容"), &SnippetMeta::default())
            .unwrap();
        assert_eq!(s.flavors(id).unwrap(), vec![text_flavor("新内容")]);
        assert!(!s.dir.join(&old).exists());
        // 小改大：新 blob 可读，旧内容不再出现
        let big2 = "y".repeat(INLINE_MAX + 1);
        s.update_snippet(id, "大", Some(&big2), &SnippetMeta::default())
            .unwrap();
        assert_eq!(s.flavors(id).unwrap(), vec![text_flavor(&big2)]);
    }

    #[test]
    fn bump_use_always_moves_snippet() {
        let mut s = mem();
        let id = s
            .create_snippet("a", "b", &SnippetMeta::default(), 1)
            .unwrap();
        s.bump_use(id, false, 99).unwrap();
        let sum = s.summary(id).unwrap().unwrap();
        assert_eq!((sum.uses, sum.copied_at), (1, 99));
    }
}
