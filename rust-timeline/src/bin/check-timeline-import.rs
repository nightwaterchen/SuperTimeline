use chrono::Local;
use std::path::Path;
use std::process::ExitCode;
use super_timeline_rust::domain::timeline_import::{check_import, decode_import_file};
use super_timeline_rust::model::Grain;

fn main() -> ExitCode {
    let mut paths = std::env::args_os().skip(1).peekable();
    if paths.peek().is_none() {
        eprintln!("用法：check-timeline-import 文件.json [更多文件…]");
        return ExitCode::from(64);
    }
    let mut failed = false;
    for path in paths {
        failed |= !check(Path::new(&path));
    }
    ExitCode::from(u8::from(failed))
}

fn check(path: &Path) -> bool {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            println!("无法读取 {}：{err}", path.display());
            return false;
        }
    };
    let checked = decode_import_file(&bytes)
        .and_then(|doc| check_import(&doc, Local::now().fixed_offset()).map(|_| doc));
    let doc = match checked {
        Ok(doc) => doc,
        Err(problems) => {
            println!("有 {} 个问题  {}", problems.len(), path.display());
            for problem in problems {
                println!("      · {problem}");
            }
            return false;
        }
    };
    let counts = doc.grain_counts();
    let parts = [
        Grain::Year,
        Grain::Month,
        Grain::Day,
        Grain::Time,
        Grain::None,
    ]
    .into_iter()
    .filter_map(|grain| {
        let count = counts[grain.index() as usize];
        (count > 0).then(|| format!("{} {count}", grain.label()))
    })
    .collect::<Vec<_>>()
    .join(" · ");
    let target = if doc.under.is_empty() {
        format!("「{}」的一级事项", doc.plan_title)
    } else {
        format!("「{} › {}」下面", doc.plan_title, doc.under.join(" › "))
    };
    println!("通过  {}", path.display());
    println!("      导入到{target}，共 {} 项：{parts}", doc.item_count());
    if let Some(parent) = doc.under.last() {
        println!("      「{parent}」的时间范围需在应用里导入时核对");
    }
    true
}
