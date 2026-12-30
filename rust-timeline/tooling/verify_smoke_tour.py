"""用真实窗口和临时便携工作区验证巡检。参数为发行目录、验证输出目录。"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import uuid


release, base = map(Path, sys.argv[1:3])
run = base.absolute() / f"tour-{uuid.uuid4()}"
data = run / "data"
data.mkdir(parents=True)
# An older binary using its default data directory must also stay inside this test.
exe = shutil.copy2(release / "super-timeline.exe", run)
env = dict(os.environ, TEMP=str(run), TMP=str(run), LOCALAPPDATA=str(run))


def local(op, args):
    result = subprocess.run(
        [release / "timeline-assistant.exe", "--data-dir", data, op, "-"],
        input=json.dumps(args).encode(), capture_output=True, env=env, timeout=15,
    )
    assert result.returncode == 0, result.stderr.decode()
    return json.loads(result.stdout)


def snapshot():
    return {
        p.relative_to(data): (p.stat().st_mtime_ns, hashlib.sha256(p.read_bytes()).digest())
        if p.is_file() else None
        for p in data.rglob("*")
    }


def tour(name, options, expected):
    shots = run / name
    before = snapshot()
    subprocess.run([exe, *options, "--smoke-tour", shots], env=env, timeout=60, check=True)
    assert snapshot() == before, f"{name} 改动了工作区、草案或会话"
    assert local("draft_list", {"session_id": sid})[0]["status"] == "pending"
    files = sorted(shots.glob("*.png"))
    assert [p.stem for p in files] == expected, files
    assert len({hashlib.sha256(p.read_bytes()).digest() for p in files}) == len(files), "截图重复"
    print(f"{name} 通过，{len(files)} 张不同截图，工作区未改动，草案仍待确认", flush=True)


sid = local("session_sync", {
    "external_id": "tour", "coverage": "full", "source": "巡检测试",
    "messages": [{"id": "1", "role": "user", "text": "生成一份待确认草案。"}],
})["session_id"]
local("propose_changes", {
    "session_id": sid, "new_plan": {"name": "巡检不得写入"},
    "operations": [{"op": "add_session", "title": "临时样本",
                    "start": "2027-01-02T19:00", "end": "2027-01-02T21:00"}],
})
assert not (data / "workspace.json").exists()
assert local("draft_list", {"session_id": sid})[0]["status"] == "pending"
dialogs = ["08-mcp-connector", "09-categories", "10-settings-appearance",
           "11-settings-holidays-restday"]
tour("empty", ["--data-dir", data], dialogs + ["12-new-plan"])
tour("default", [], dialogs + ["12-task-review-and-timeline"])

fixture = Path(__file__).resolve().parents[1] / "test-fixtures" / "snapshot_v4.json"
subprocess.run([release / "super-timeline-data.exe", "migrate", fixture, data],
               check=True, env=env, timeout=15, stdout=subprocess.DEVNULL)
assert (data / "workspace.json").is_file()
tour("workspace", ["--data-dir", data], dialogs + ["12-task-review-and-timeline"])
tour("demo", ["--demo", "--data-dir", data], [
    "01-timeline-wide", "02-day-wide", "03-week-wide", "04-month-wide", "05-year-wide",
    "06-day-narrow-460x740", "07-export-v1-dialog",
])
print("巡检证据", run)
