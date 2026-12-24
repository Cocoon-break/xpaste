//! 在新目录合成 400 MB 记录，测量预热后的未命中查询。只接收不存在的目录。
use std::{path::PathBuf, time::Instant};
use xpaste_core::{Kind, Snapshot, Store, capture};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(std::env::args_os().nth(1).ok_or("请指定新的测试目录")?);
    std::fs::create_dir(&dir)?;
    let start = Instant::now();
    let mut store = Store::open(&dir)?;
    println!("首次打开 {:?}", start.elapsed());
    let body = "meeting agenda 1234 ".repeat(4000);
    for id in 0..5000 {
        let text = format!(
            "{id:05} {}\n{}",
            if id % 4 == 0 { "会议" } else { "notes" },
            body
        );
        let snap = Snapshot {
            text: Some(text),
            ..Default::default()
        };
        store.insert_or_merge(&capture::build_record(snap, Kind::Text, id), id, 5000)?;
    }
    drop(store);
    let start = Instant::now();
    let store = Store::open(&dir)?;
    println!(
        "已有库打开 {:?}，数据库 {} 字节",
        start.elapsed(),
        dir.join("xpaste.db").metadata()?.len()
    );
    for n in [1, 2, 3, 8, 65] {
        let q = "z".repeat(n);
        let mut times = Vec::new();
        for i in 0..103 {
            let start = Instant::now();
            let hits = store.search_hits(&q)?;
            assert!(hits.is_empty());
            if i >= 3 {
                times.push(start.elapsed());
            }
        }
        times.sort_unstable();
        println!("{n} 字符 p50 {:?} p95 {:?}", times[49], times[94]);
    }
    Ok(())
}
