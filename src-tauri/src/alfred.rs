//! 从 Alfred 读片段（M25 规则 16）：本机设置目录或 `.alfredsnippets`（zip）。
//! 每条的关键词 = 分组前缀 + keyword + 后缀，去掉空白。

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::commands::snippets::SnippetItem;
use crate::error::AppError;

pub struct AlfredGroup {
    pub name: String,
    // 前后缀只给 macOS 的本机扫描（alfred_scan）显示；Windows 只导入 .alfredsnippets，用不到这两个字段
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub prefix: String,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub suffix: String,
    pub items: Vec<SnippetItem>,
}

#[derive(Deserialize)]
struct Wrap {
    alfredsnippet: Raw,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    name: String,
    #[serde(default)]
    keyword: String,
    #[serde(default)]
    snippet: String,
    #[serde(default)]
    dontautoexpand: bool,
}

const MAX_ENTRIES: usize = 10_000;
/// 与片段内容上限一致：5 MB
const MAX_ENTRY: u64 = 5 * 1024 * 1024;
/// 读入的条目加起来最多 50 MB
const MAX_TOTAL: usize = 50 * 1024 * 1024;

fn bad() -> AppError {
    AppError::Invalid("这不是 Alfred 导出的片段文件".into())
}

fn cut100(s: &str) -> String {
    s.chars().take(100).collect()
}

/// 名字为空时依次用关键词、内容首行。
fn to_item(raw: Raw, prefix: &str, suffix: &str) -> SnippetItem {
    let kw: String = format!("{prefix}{}{suffix}", raw.keyword)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let name = [
        raw.name.trim(),
        raw.keyword.trim(),
        raw.snippet.lines().next().unwrap_or("").trim(),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .map(cut100)
    .unwrap_or_default();
    // 没写关键词的不加前后缀，保持无关键词
    let has_kw = !raw.keyword.trim().is_empty();
    SnippetItem {
        name,
        text: raw.snippet,
        keyword: has_kw.then_some(kw),
        auto_expand: has_kw && !raw.dontautoexpand,
    }
}

/// info.plist 里的前后缀；读不出来当空。
fn affixes(plist: Option<&[u8]>) -> (String, String) {
    let Some(v) = plist.and_then(|b| plist::Value::from_reader(std::io::Cursor::new(b)).ok())
    else {
        return Default::default();
    };
    let get = |k: &str| {
        v.as_dictionary()
            .and_then(|d| d.get(k))
            .and_then(|x| x.as_string())
            .unwrap_or("")
            .to_string()
    };
    (get("snippetkeywordprefix"), get("snippetkeywordsuffix"))
}

fn build(name: &str, plist: Option<&[u8]>, jsons: &[Vec<u8>]) -> Option<AlfredGroup> {
    let (prefix, suffix) = affixes(plist);
    let items: Vec<_> = jsons
        .iter()
        .filter_map(|b| serde_json::from_slice::<Wrap>(b).ok())
        .map(|w| to_item(w.alfredsnippet, &prefix, &suffix))
        .collect();
    (!items.is_empty()).then(|| AlfredGroup {
        name: name.into(),
        prefix,
        suffix,
        items,
    })
}

/// 本机 Alfred 设置目录：先认 prefs.json 的 `current`，没有就用默认的 Alfred.alfredpreferences。
pub fn prefs_dir(home: &Path) -> Option<PathBuf> {
    let base = home.join("Library/Application Support/Alfred");
    let cur = std::fs::read(base.join("prefs.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["current"].as_str().map(PathBuf::from))
        .filter(|s| !s.as_os_str().is_empty());
    let dir = cur.unwrap_or_else(|| base.join("Alfred.alfredpreferences"));
    dir.is_dir().then_some(dir)
}

/// 读 `snippets/<组>/*.json` 与 `info.plist`；空分组、读不了的分组略过（像读不了的 json 一样）。
pub fn read_prefs(dir: &Path) -> Result<Vec<AlfredGroup>, AppError> {
    let mut out = Vec::new();
    // 没有 snippets 目录：当作没有分组
    let Ok(rd) = std::fs::read_dir(dir.join("snippets")) else {
        return Ok(out);
    };
    let mut groups: Vec<_> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    groups.sort();
    let mut unreadable = 0;
    for g in groups {
        let Ok(rd) = std::fs::read_dir(&g) else {
            unreadable += 1;
            continue;
        };
        let mut files: Vec<_> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        let jsons: Vec<_> = files.iter().filter_map(|p| std::fs::read(p).ok()).collect();
        let plist = std::fs::read(g.join("info.plist")).ok();
        let name = g
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.extend(build(&name, plist.as_deref(), &jsons));
    }
    if unreadable > 0 {
        log::warn!("alfred 跳过读不了的分组 {unreadable} 个");
    }
    Ok(out)
}

/// 读 `.alfredsnippets`（zip）；没有任何片段时报“这不是 Alfred 导出的片段文件”。
pub fn read_bundle(bytes: &[u8], name: &str) -> Result<AlfredGroup, AppError> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| bad())?;
    // 防压缩炸弹：条目数、每条解压后大小与读入总量都设上限
    if z.len() > MAX_ENTRIES {
        return Err(bad());
    }
    let (mut plist, mut jsons, mut total) = (None, Vec::new(), 0);
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|_| bad())?;
        let n = f.name_raw().iter().map(|&b| b as char).collect::<String>();
        let base = n.rsplit('/').next().unwrap_or("");
        // 跳过 macOS 打包带的 __MACOSX/ 与 ._ 开头的 AppleDouble 文件
        if n.starts_with("__MACOSX/") || base.starts_with("._") {
            continue;
        }
        let is_json = base.ends_with(".json");
        if !is_json && base != "info.plist" {
            continue;
        }
        let mut buf = Vec::new();
        f.take(MAX_ENTRY + 1)
            .read_to_end(&mut buf)
            .map_err(|_| bad())?;
        total += buf.len();
        if buf.len() as u64 > MAX_ENTRY || total > MAX_TOTAL {
            return Err(bad());
        }
        if is_json {
            jsons.push((n, buf));
        } else {
            plist = Some(buf);
        }
    }
    jsons.sort_by(|a, b| a.0.cmp(&b.0));
    let jsons: Vec<_> = jsons.into_iter().map(|j| j.1).collect();
    build(name, plist.as_deref(), &jsons).ok_or_else(bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xpaste-alfred-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>snippetkeywordprefix</key><string>//</string><key>snippetkeywordsuffix</key><string></string></dict></plist>"#;
    const A: &str =
        r#"{"alfredsnippet":{"name":"家","keyword":"addr","snippet":"xx路1号","uid":"1"}}"#;
    const B: &str = r#"{"alfredsnippet":{"name":"公司","keyword":"co","snippet":"yy","uid":"2","dontautoexpand":true}}"#;

    #[test]
    fn reads_prefs_dir_with_prefix_and_dontautoexpand() {
        let d = tmp("prefs");
        let g = d.join("snippets/地址");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("info.plist"), PLIST).unwrap();
        std::fs::write(g.join("a.json"), A).unwrap();
        std::fs::write(g.join("b.json"), B).unwrap();
        let gs = read_prefs(&d).unwrap();
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].name, "地址");
        assert_eq!(gs[0].prefix, "//");
        let i = &gs[0].items;
        assert_eq!(i[0].keyword.as_deref(), Some("//addr"));
        assert_eq!(i[1].keyword.as_deref(), Some("//co"));
        assert!(i[0].auto_expand && !i[1].auto_expand);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn prefs_dir_follows_current() {
        let h = tmp("home");
        assert_eq!(prefs_dir(&h), None);
        let base = h.join("Library/Application Support/Alfred");
        let def = base.join("Alfred.alfredpreferences");
        std::fs::create_dir_all(&def).unwrap();
        assert_eq!(prefs_dir(&h), Some(def));
        let other = h.join("drive/Alfred.alfredpreferences");
        std::fs::create_dir_all(&other).unwrap();
        // 用 serde_json 生成：Windows 路径里的反斜杠要转义，手拼的 JSON 会读不出来
        std::fs::write(
            base.join("prefs.json"),
            serde_json::json!({ "current": other }).to_string(),
        )
        .unwrap();
        assert_eq!(prefs_dir(&h), Some(other));
        std::fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn bundle_zip_and_bad_file() {
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("info.plist", o).unwrap();
            z.write_all(PLIST.as_bytes()).unwrap();
            z.start_file("a.json", o).unwrap();
            z.write_all(A.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let g = read_bundle(&buf, "包").unwrap();
        assert_eq!(g.items.len(), 1);
        assert_eq!(g.items[0].keyword.as_deref(), Some("//addr"));
        let e = read_bundle(b"not zip", "包").err().unwrap();
        assert_eq!(e.to_string(), "这不是 Alfred 导出的片段文件");
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let o = zip::write::SimpleFileOptions::default();
            for (n, b) in files {
                z.start_file(*n, o).unwrap();
                z.write_all(b).unwrap();
            }
            z.finish().unwrap();
        }
        buf
    }

    #[test]
    fn bundle_skips_appledouble_and_caps_size() {
        let z = zip_of(&[
            ("a/info.plist", PLIST.as_bytes()),
            ("a/x.json", A.as_bytes()),
            ("__MACOSX/a/._info.plist", b"junk"),
            ("__MACOSX/a/._x.json", b"junk"),
        ]);
        let g = read_bundle(&z, "包").unwrap();
        assert_eq!((g.prefix.as_str(), g.items.len()), ("//", 1));
        let big = vec![b' '; MAX_ENTRY as usize + 1];
        let z = zip_of(&[("big.json", &big)]);
        assert!(read_bundle(&z, "包").is_err());
    }

    /// 每条都不超过单条上限，但加起来超过总量上限：同样当坏文件（防压缩炸弹）
    #[test]
    fn bundle_caps_total_size() {
        let mut big = A.as_bytes().to_vec();
        big.resize(MAX_ENTRY as usize, b' ');
        let n = MAX_TOTAL / MAX_ENTRY as usize + 1;
        let names: Vec<String> = (0..n).map(|i| format!("{i}.json")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &big[..])).collect();
        assert!(read_bundle(&zip_of(&files), "包").is_err());
        // 不到上限的照常读
        assert!(read_bundle(&zip_of(&files[..2]), "包").is_ok());
    }

    #[test]
    #[cfg(unix)]
    fn unreadable_group_is_skipped() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("unread");
        let ok = d.join("snippets/好");
        let locked = d.join("snippets/锁");
        std::fs::create_dir_all(&ok).unwrap();
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(ok.join("a.json"), A).unwrap();
        std::fs::write(locked.join("a.json"), A).unwrap();
        std::fs::write(d.join("snippets/文件"), "x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let gs = read_prefs(&d);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        let names: Vec<_> = gs.unwrap().into_iter().map(|g| g.name).collect();
        assert_eq!(names, ["好"]);
    }

    #[test]
    fn prefs_without_snippets_dir_is_empty() {
        let d = tmp("nosn");
        assert!(read_prefs(&d).unwrap().is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn empty_name_falls_back() {
        let r = |n: &str, k: &str, s: &str| {
            to_item(
                Raw {
                    name: n.into(),
                    keyword: k.into(),
                    snippet: s.into(),
                    dontautoexpand: false,
                },
                "",
                "",
            )
        };
        assert_eq!(r("", "k", "text").name, "k");
        assert_eq!(r("", "", "第一行\n第二行").name, "第一行");
        assert_eq!(r("", "", &"字".repeat(150)).name.chars().count(), 100);
    }

    /// 真机核对：只打印分组数与条数。`cargo test -p xpaste alfred::tests::real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_prefs_counts() {
        let home = PathBuf::from(std::env::var("HOME").unwrap());
        let gs = read_prefs(&prefs_dir(&home).unwrap()).unwrap();
        let counts: Vec<_> = gs.iter().map(|g| g.items.len()).collect();
        println!("groups={} items={counts:?}", gs.len());
    }
}
