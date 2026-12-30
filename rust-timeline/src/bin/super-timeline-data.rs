use std::{error::Error, path::PathBuf};
use super_timeline_rust::storage::{DirectoryRepository, decode_legacy_import};

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [command, source] if command == "check-legacy" => {
            let source = PathBuf::from(source);
            let data = decode_legacy_import(&std::fs::read(&source)?)?;
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "source": source,
                "schedules": data.schedules.len(),
                "plans": data.timelines.len(),
            }))?);
        }
        [command, source, target] if command == "preview-migration" || command == "migrate" => {
            let target = PathBuf::from(target);
            if !target.is_absolute() { return Err("目标数据目录应为绝对路径".into()); }
            let repository = DirectoryRepository::open(target)?;
            let preview = repository.preview_migration(&PathBuf::from(source))?;
            let mut report = serde_json::to_value(&preview)?;
            if command == "migrate" {
                let result = repository.commit_migration(preview)?;
                let loaded = repository.load()?.ok_or("迁移文件无法重读")?;
                if serde_json::to_value(&result)? != serde_json::to_value(&loaded)? {
                    return Err("迁移后重读结果不一致".into());
                }
                report["migration"] = serde_json::to_value(&loaded.migration)?;
                report["savedAndReloaded"] = true.into();
            }
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        _ => return Err("用法\n  super-timeline-data check-legacy <旧文本或旧 JSON>\n  super-timeline-data preview-migration <来源> <目标绝对目录>\n  super-timeline-data migrate <来源> <目标绝对目录>".into()),
    }
    Ok(())
}
