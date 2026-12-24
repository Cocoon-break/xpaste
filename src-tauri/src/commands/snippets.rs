//! 片段的导出与导入（M25 规则 11）：只有文字类片段进文件，JSON，同名同内容的跳过。

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use xpaste_core::SnippetMeta;

use crate::clock::now_ms;
use crate::error::AppError;
use crate::events::{RECORD_ADDED, emit_summary};
use crate::state::AppState;

/// 导出文件的内容。`app`、`kind` 用来认出这是不是 xPaste 导出的片段文件。
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetFile {
    pub app: String,
    pub kind: String,
    pub version: u32,
    pub exported_at: i64,
    pub snippets: Vec<SnippetItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnippetItem {
    pub name: String,
    pub text: String,
    /// version 1 文件没有这两个字段（M25 规则 10、12）
    #[serde(default)]
    pub keyword: Option<String>,
    #[serde(default, rename = "autoExpand")]
    pub auto_expand: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    /// 写进文件的片段数
    pub exported: u32,
    /// 图片、文件片段：依赖本机的文件，不导出
    pub skipped: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: u32,
    /// 名字和内容都一样的已有片段
    pub skipped: u32,
    /// 名字不合规（空、超过 100 个字）或内容为空的，没有导入
    pub invalid: u32,
    /// 关键词不合规或与已有片段重名、被清空的片段名字（M25 规则 12）
    pub cleared: Vec<String>,
    /// `cleared` 里因关键词不合规（有空白、超过 32 个字符）清空的个数，其余是重名
    pub invalid_keywords: u32,
}

/// 导入计划：要新建的、跳过数、建不出来的个数、关键词被清空的片段名及其中不合规的个数。
#[derive(Debug)]
pub struct ImportPlan {
    pub items: Vec<SnippetItem>,
    pub skipped: u32,
    /// 名字不合规或内容为空，`create_snippet` 会拒绝的
    pub invalid: u32,
    pub cleared: Vec<String>,
    pub invalid_keywords: u32,
}

/// 解析导出文件；不是 xPaste 导出的片段文件时报错（M25 规则 11）。
pub fn parse_file(bytes: &[u8]) -> Result<SnippetFile, AppError> {
    let bad = || AppError::Invalid("这不是 xPaste 导出的片段文件".into());
    let f: SnippetFile = serde_json::from_slice(bytes).map_err(|_| bad())?;
    if f.app != "xPaste" || f.kind != "snippets" {
        return Err(bad());
    }
    Ok(f)
}

/// 挑出要新建的：名字不合规或内容为空的不建、也不占关键词；名字和内容都与已有片段相同的跳过；文件里重复的只建一次。
/// 关键词不合法、或与已有片段、本次先导入的片段重名时清空关键词与自动展开，名字记入 `cleared`（M25 规则 12）。
///
/// `taken` 是所有未删除片段（含图片、文件片段）已占用的关键词。
#[cfg(test)]
fn plan_import(items: &[SnippetItem], existing: &[SnippetItem], taken: &[String]) -> ImportPlan {
    plan_import_with_case(items, existing, taken, true)
}

fn plan_import_with_case(
    items: &[SnippetItem],
    existing: &[SnippetItem],
    taken: &[String],
    match_case: bool,
) -> ImportPlan {
    let mut have: Vec<SnippetItem> = existing.to_vec();
    let mut plan = ImportPlan {
        items: Vec::new(),
        skipped: 0,
        invalid: 0,
        cleared: Vec::new(),
        invalid_keywords: 0,
    };
    for it in items {
        // 名字按存入时的口径去掉首尾空白再比（create_snippet 经 snippet_name 会 trim）
        let mut it = SnippetItem {
            name: it.name.trim().into(),
            ..it.clone()
        };
        if xpaste_core::snippet_name(&it.name).is_err()
            || xpaste_core::store::check_snippet_text(&it.text).is_err()
        {
            plan.invalid += 1;
            continue;
        }
        if have.iter().any(|e| e.name == it.name && e.text == it.text) {
            plan.skipped += 1;
            continue;
        }
        if let Some(raw) = it.keyword.take() {
            // 空白关键词算没有关键词，不清空也不算不合规
            match xpaste_core::snippet_keyword(&raw) {
                Ok(None) => {}
                Ok(Some(k))
                    if !taken.contains(&k)
                        && !have.iter().any(|e| {
                            e.keyword.as_ref().is_some_and(|key| {
                                key == &k
                                    || (!match_case
                                        && e.auto_expand
                                        && it.auto_expand
                                        && key.eq_ignore_ascii_case(&k))
                            })
                        }) =>
                {
                    it.keyword = Some(k);
                }
                r => {
                    plan.invalid_keywords += u32::from(r.is_err());
                    plan.cleared.push(it.name.clone());
                }
            }
        }
        if it.keyword.is_none() {
            it.auto_expand = false;
        }
        plan.items.push(it.clone());
        have.push(it);
    }
    plan
}

fn existing(state: &AppState) -> Result<Vec<SnippetItem>, AppError> {
    Ok(state
        .store()
        .text_snippets()?
        .into_iter()
        .map(|s| SnippetItem {
            name: s.name,
            text: s.text,
            keyword: s.keyword,
            auto_expand: s.auto_expand,
        })
        .collect())
}

/// 把文字类片段写成 JSON 文件；`path` 由前端的系统保存窗口给出。
#[tauri::command(async)]
pub fn export_snippets(state: State<'_, AppState>, path: String) -> Result<ExportReport, AppError> {
    let (items, total) = {
        let store = state.store();
        (store.text_snippets()?, store.count_snippets()?)
    };
    let file = SnippetFile {
        app: "xPaste".into(),
        kind: "snippets".into(),
        version: 2,
        exported_at: now_ms(),
        snippets: items
            .into_iter()
            .map(|s| SnippetItem {
                name: s.name,
                text: s.text,
                keyword: s.keyword,
                auto_expand: s.auto_expand,
            })
            .collect(),
    };
    let exported = file.snippets.len() as u32;
    let json = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
    std::fs::write(&path, json)?;
    log::info!("导出片段 {exported} 个");
    Ok(ExportReport {
        exported,
        skipped: total.saturating_sub(exported),
    })
}

/// 读入导出文件，新建没有的片段；名字和内容都一样的跳过。
#[tauri::command(async)]
pub fn import_snippets(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<ImportReport, AppError> {
    let bytes = std::fs::read(&path)?;
    let file = parse_file(&bytes)?;
    let r = create_planned(&app, &state, &file.snippets)?;
    log::info!(
        "导入片段 {} 个，跳过 {} 个已有，{} 个不合规，{} 个关键词被清空（其中不合规 {} 个，其余重名）",
        r.imported,
        r.skipped,
        r.invalid,
        r.cleared.len(),
        r.invalid_keywords
    );
    Ok(r)
}

/// 走 `plan_import`，逐条新建，最后刷新自动展开（M25 规则 12）。
fn create_planned(
    app: &AppHandle,
    state: &AppState,
    items: &[SnippetItem],
) -> Result<ImportReport, AppError> {
    let match_case = state.settings().expansion_match_case;
    let ImportPlan {
        items: create,
        skipped,
        mut invalid,
        cleared,
        invalid_keywords,
    } = plan_import_with_case(
        items,
        &existing(state)?,
        &state.store().snippet_keywords()?,
        match_case,
    );
    // 计划里已挑掉不合规的；这里再被拒绝的（理应没有）一并算进不合规
    let mut imported = 0;
    for it in create {
        let meta = SnippetMeta {
            keyword: it.keyword,
            auto_expand: it.auto_expand,
        };
        let r = state
            .store()
            .create_snippet(&it.name, &it.text, &meta, now_ms());
        match r {
            Ok(id) => {
                imported += 1;
                emit_summary(app, RECORD_ADDED, id);
            }
            Err(xpaste_core::CoreError::InvalidSettings(_)) => invalid += 1,
            Err(e) => return Err(e.into()),
        }
    }
    crate::expand::refresh(app);
    Ok(ImportReport {
        imported,
        skipped,
        invalid,
        cleared,
        invalid_keywords,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlfredGroupView {
    pub name: String,
    pub count: u32,
    pub auto_count: u32,
    pub prefix: String,
    pub suffix: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlfredScan {
    pub path: String,
    pub groups: Vec<AlfredGroupView>,
}

/// 本机 Alfred 的片段分组（M25 规则 16）；没装、读不到或在 Windows 上返回 None。
#[tauri::command(async)]
pub fn alfred_scan() -> Result<Option<AlfredScan>, AppError> {
    #[cfg(not(target_os = "macos"))]
    return Ok(None);
    #[cfg(target_os = "macos")]
    {
        let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
            return Ok(None);
        };
        let Some(dir) = crate::alfred::prefs_dir(&home) else {
            return Ok(None);
        };
        let groups = crate::alfred::read_prefs(&dir)?
            .into_iter()
            .map(|g| AlfredGroupView {
                count: g.items.len() as u32,
                auto_count: g.items.iter().filter(|i| i.auto_expand).count() as u32,
                name: g.name,
                prefix: g.prefix,
                suffix: g.suffix,
            })
            .collect();
        Ok(Some(AlfredScan {
            path: dir.to_string_lossy().into_owned(),
            groups,
        }))
    }
}

/// 从 Alfred 导入：`file` 有值读 `.alfredsnippets`，否则读本机设置里 `groups` 中的分组。
#[tauri::command(async)]
pub fn alfred_import(
    app: AppHandle,
    state: State<'_, AppState>,
    groups: Vec<String>,
    file: Option<String>,
) -> Result<ImportReport, AppError> {
    let items: Vec<SnippetItem> = if let Some(path) = file {
        let name = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        crate::alfred::read_bundle(&std::fs::read(&path)?, &name)?.items
    } else {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let dir = home
            .and_then(|h| crate::alfred::prefs_dir(&h))
            .ok_or_else(|| AppError::Invalid("没有找到本机的 Alfred".into()))?;
        crate::alfred::read_prefs(&dir)?
            .into_iter()
            .filter(|g| groups.contains(&g.name))
            .flat_map(|g| g.items)
            .collect()
    };
    let r = create_planned(&app, &state, &items)?;
    log::info!(
        "alfred 导入 imported={} skipped={} cleared={} invalid_keywords={} invalid={}",
        r.imported,
        r.skipped,
        r.cleared.len(),
        r.invalid_keywords,
        r.invalid
    );
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(name: &str, text: &str) -> SnippetItem {
        SnippetItem {
            name: name.into(),
            text: text.into(),
            keyword: None,
            auto_expand: false,
        }
    }

    #[test]
    fn import_keeps_text_on_case_conflicts() {
        let old = [kit("签名", "old", Some(";sig"))];
        let items = [
            kit("新签名", "one", Some(";SIG")),
            kit("会议", "two", Some(";meet")),
            kit("新会议", "three", Some(";MEET")),
        ];
        let p = plan_import_with_case(&items, &old, &[], false);
        assert_eq!(p.cleared, ["新签名", "新会议"]);
        assert_eq!(p.invalid, 0);
        assert_eq!(p.items.len(), 3);
        assert_eq!(p.items[0].text, "one");
        assert!(p.items[0].keyword.is_none() && !p.items[0].auto_expand);
        assert!(p.items[1].auto_expand);
        assert!(p.items[2].keyword.is_none() && !p.items[2].auto_expand);
        assert!(
            plan_import_with_case(&items, &old, &[], true)
                .cleared
                .is_empty()
        );
    }

    fn kit(n: &str, t: &str, k: Option<&str>) -> SnippetItem {
        SnippetItem {
            keyword: k.map(Into::into),
            auto_expand: k.is_some(),
            ..it(n, t)
        }
    }

    #[test]
    fn parse_rejects_other_files() {
        assert!(parse_file(b"hello").is_err());
        assert!(
            parse_file(
                br#"{"app":"other","kind":"snippets","version":1,"exportedAt":0,"snippets":[]}"#
            )
            .is_err()
        );
        let f = parse_file(br#"{"app":"xPaste","kind":"snippets","version":1,"exportedAt":0,"snippets":[{"name":"a","text":"b"}]}"#).unwrap();
        assert_eq!(f.snippets, [it("a", "b")]);
    }

    #[test]
    fn plan_import_skips_same_name_and_text() {
        let existing = [it("地址", "上海"), it("电话", "138")];
        let ImportPlan {
            items: create,
            skipped,
            ..
        } = plan_import(
            &[
                it("地址", "上海"),
                it("地址", "北京"),
                it("新", "x"),
                it("新", "x"),
            ],
            &existing,
            &[],
        );
        // 同名不同内容照常导入；文件里重复的只建一次
        assert_eq!(create, [it("地址", "北京"), it("新", "x")]);
        assert_eq!(skipped, 2);
        // 名字首尾空白按存入时的口径去掉再比（create_snippet 会 trim）
        let ImportPlan {
            items: create,
            skipped,
            ..
        } = plan_import(
            &[it(" 地址 ", "上海"), it("新 ", "y"), it("新", "y")],
            &existing,
            &[],
        );
        assert_eq!(create, [it("新", "y")]);
        assert_eq!(skipped, 2);
    }

    #[test]
    fn export_then_import_round_trip() {
        let state = AppState::for_test();
        let (a, b) = {
            let mut s = state.store();
            (
                s.create_snippet("地址", "上海市徐汇区", &SnippetMeta::default(), 1)
                    .unwrap(),
                s.create_snippet("命令", "pnpm i", &SnippetMeta::default(), 2)
                    .unwrap(),
            )
        };
        assert!(a > 0 && b > 0);
        let existing = existing(&state).unwrap();
        assert_eq!(existing, [it("地址", "上海市徐汇区"), it("命令", "pnpm i")]);
        let p = plan_import(&existing, &existing, &[]);
        assert!(p.items.is_empty());
        assert_eq!(p.skipped, 2);
    }

    #[test]
    fn plan_import_clears_clashing_keywords() {
        let existing = vec![kit("已有", "x", Some("hsn"))];
        let p = plan_import(
            &[
                kit("A", "a", Some("hsn")),
                kit("B", "b", Some("k")),
                kit("C", "c", Some("k")),
                kit("D", "d", Some("a b")),
            ],
            &existing,
            &[],
        );
        assert_eq!(p.items.len(), 4);
        assert_eq!(p.cleared, vec!["A".to_string(), "C".into(), "D".into()]);
        // D 是不合规，A、C 是重名：分开计数，文案分开说
        assert_eq!(p.invalid_keywords, 1);
        assert_eq!(
            (p.items[0].keyword.clone(), p.items[0].auto_expand),
            (None, false)
        );
        assert_eq!(p.items[1].keyword.as_deref(), Some("k"));
    }

    #[test]
    fn plan_import_drops_invalid_before_claiming_keywords() {
        // 内容为空、名字不合规的建不出来：不能先占着关键词，害后面合法的被清空
        let long = "名".repeat(101);
        let p = plan_import(
            &[
                kit("A", " ", Some(";sig")),
                kit(&long, "x", Some(";sig")),
                kit(" ", "x", Some(";sig")),
                kit("B", "正文", Some(";sig")),
            ],
            &[],
            &[],
        );
        assert_eq!(p.invalid, 3);
        assert!(p.cleared.is_empty());
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.items[0].keyword.as_deref(), Some(";sig"));
    }

    #[test]
    fn plan_import_blank_keyword_is_no_keyword() {
        // 空白关键词算没有关键词：不清空、不算不合规，自动展开去掉
        let mut x = kit("A", "a", Some("  "));
        x.auto_expand = true;
        let p = plan_import(&[x], &[], &[]);
        assert!(p.cleared.is_empty());
        assert_eq!(p.invalid_keywords, 0);
        assert_eq!(
            (p.items[0].keyword.clone(), p.items[0].auto_expand),
            (None, false)
        );
    }

    #[test]
    fn plan_import_clears_keyword_held_by_non_text_snippet() {
        // 图片、文件片段不在 text_snippets 里，关键词却占着：由 taken 传入
        let taken = vec!["hsn".to_string()];
        let p = plan_import(&[kit("A", "a", Some("hsn"))], &[], &taken);
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.items[0].keyword, None);
        assert_eq!(p.cleared, vec!["A".to_string()]);
        assert_eq!(p.invalid_keywords, 0);
    }

    #[test]
    fn import_v1_file_still_works() {
        let v1 = br#"{"app":"xPaste","kind":"snippets","version":1,"exportedAt":1,"snippets":[{"name":"n","text":"t"}]}"#;
        let f = parse_file(v1).unwrap();
        assert_eq!(
            (f.snippets[0].keyword.clone(), f.snippets[0].auto_expand),
            (None, false)
        );
    }

    #[test]
    fn export_v2_round_trip_keeps_keyword() {
        let state = AppState::for_test();
        let meta = SnippetMeta {
            keyword: Some("hsn".into()),
            auto_expand: true,
        };
        state
            .store()
            .create_snippet("地址", "上海", &meta, 1)
            .unwrap();
        let items = existing(&state).unwrap();
        let file = SnippetFile {
            app: "xPaste".into(),
            kind: "snippets".into(),
            version: 2,
            exported_at: 1,
            snippets: items,
        };
        let v: serde_json::Value = serde_json::to_value(&file).unwrap();
        assert_eq!(v["version"], 2);
        assert_eq!(v["snippets"][0]["keyword"], "hsn");
        assert_eq!(v["snippets"][0]["autoExpand"], true);
        let back = parse_file(&serde_json::to_vec(&v).unwrap()).unwrap();
        let fresh = AppState::for_test();
        let p = plan_import(&back.snippets, &existing(&fresh).unwrap(), &[]);
        assert!(p.cleared.is_empty());
        let it = &p.items[0];
        let meta = SnippetMeta {
            keyword: it.keyword.clone(),
            auto_expand: it.auto_expand,
        };
        let id = fresh
            .store()
            .create_snippet(&it.name, &it.text, &meta, 1)
            .unwrap();
        let sum = fresh.store().summary(id).unwrap().unwrap();
        assert_eq!(sum.snippet_keyword.as_deref(), Some("hsn"));
    }
}
