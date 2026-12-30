"""用独立的命令行进程检验智能体工作流。参数为助手程序、测试输出目录。"""
import json
from pathlib import Path
import subprocess
import sys
import uuid


exe, base = map(Path, sys.argv[1:3])
data = base.absolute() / f"agent-{uuid.uuid4()}" / "演示 $user's 时间线"
command = [exe, "--data-dir", data, "agent"]
workspace = data / "workspace.json"


def call(name, params=None, *, denied=False):
    result = subprocess.run(
        command + [name] + ([] if params is None else ["-"]),
        input=json.dumps(params, ensure_ascii=False) if params is not None else "",
        capture_output=True, encoding="utf-8", timeout=10,
    )
    if denied:
        assert result.returncode != 0 and result.stderr, (name, result.stdout)
        return
    assert result.returncode == 0, (name, result.stderr)
    if name in {"prompt", "skill"}:
        return result.stdout
    return json.loads(result.stdout)


def snapshot():
    return {p.relative_to(data): (p.stat().st_mtime_ns, p.read_bytes())
            for p in data.rglob("*") if p.is_file()}


prompt = call("prompt")
skill = Path(__file__).resolve().parents[1] / "skills" / "super-timeline" / "SKILL.md"
assert call("skill") == skill.read_text(encoding="utf-8")
assert str(data).replace("'", "''") in prompt and "& $exe @timeline skill" in prompt
info = call("tools")
assert Path(info["workspace"]) == data
tools = {t["name"]: t["inputSchema"] for t in info["tools"]}
assert set(tools) == {"get_plan", "get_progress", "find_free_slots", "draft_list",
                      "session_resume", "session_sync", "propose_changes", "confirm",
                      "reject", "undo", "source_update"}
for name in ("confirm", "reject", "undo", "source_update", "session_sync"):
    assert "user_confirmed" in tools[name]["required"]
for name in ("confirm", "reject", "undo"):
    assert {"session_id", "draft_id"} <= set(tools[name]["required"])
for name in ("chat", "mcp", "interactive", "feed_refresh", "session_list"):
    call(name, denied=True)
assert call("get_plan")["plans"] == [] and call("draft_list") == []
assert call("find_free_slots", {"from": "2027-01-02", "through": "2027-01-02",
                                "duration_minutes": 60})["slots"]
sync = {"source": "测试", "external_id": "thread-1", "coverage": "partial",
        "messages": [{"id": "1", "role": "user", "text": "周六晚上读书。"}]}
call("session_sync", sync, denied=True)
sync["user_confirmed"] = True
call("session_sync", dict(sync, messages=[]), denied=True)
call("session_sync", dict(sync, coverage=None), denied=True)
assert not data.exists()
print("提示词、内置 Skill、11 项操作和首次只读检查通过", flush=True)

sid = call("session_sync", sync)["session_id"]
assert call("session_sync", sync)["added"] == 0
other = call("session_sync", dict(sync, external_id="thread-2"))["session_id"]
params = {"new_plan": {"name": "周末阅读"}, "operations": [
    {"op": "add_session", "title": "读书", "start": "2027-01-02T19:00", "end": "2027-01-02T20:00"}]}
call("propose_changes", params, denied=True)
params["session_id"] = sid
draft = call("propose_changes", params)
assert draft["status"] == "pending" and not workspace.exists()
decision = {"session_id": sid, "draft_id": draft["draft_id"], "user_confirmed": True}
for name in ("confirm", "reject", "undo"):
    for bad in (None, False, "true"):
        call(name, dict(decision, user_confirmed=bad), denied=True)
    call(name, dict(decision, session_id=other), denied=True)
    call(name, {"draft_id": decision["draft_id"], "user_confirmed": True}, denied=True)
assert call("draft_list", {"session_id": sid}) == [draft]
assert call("draft_list", {"session_id": other}) == []
assert not workspace.exists()
assert call("reject", decision)["status"] == "rejected"
assert not workspace.exists()
call("confirm", decision, denied=True)
print("会话归属、授权校验、预览与拒绝均未改动正式计划", flush=True)

draft = call("propose_changes", params)
decision["draft_id"] = draft["draft_id"]
assert call("confirm", decision)["status"] == "confirmed"
call("confirm", decision, denied=True)
pid = draft["preview"]["plan_id"]
before = snapshot()
assert pid in call("session_resume", {"session_id": sid})["plan_ids"]
assert call("get_progress", {"plan_id": pid})["counts"]["unrecorded"] == 1
tasks = call("get_plan", {"name": "周末阅读"})["tasks"]
assert [t["title"] for t in tasks if t["scheduled"]["grain"] == "time"] == ["读书"]
assert call("draft_list", {"session_id": sid})
assert snapshot() == before
assert call("undo", decision)["status"] == "undone"
assert call("get_plan")["plans"] == []
draft = call("propose_changes", params)
decision["draft_id"] = draft["draft_id"]
assert call("confirm", decision)["status"] == "confirmed"
tasks = call("get_plan", {"plan_id": draft["preview"]["plan_id"]})["tasks"]
task, = [t for t in tasks if t["title"] == "读书"]
source = {"task_id": task["task_id"], "title": task["title"],
          "source_url": "https://example.com/reading"}
before = snapshot()
call("source_update", source, denied=True)
assert snapshot() == before
receipt = call("source_update", dict(source, user_confirmed=True))
assert receipt["source_url"] == source["source_url"] and receipt["task_id"] == task["task_id"]
tasks = call("get_plan", {"plan_id": draft["preview"]["plan_id"]})["tasks"]
updated, = [t for t in tasks if t["task_id"] == task["task_id"]]
assert "notes" in updated and updated["source"]["sourceUrl"] == source["source_url"]
assert updated["cover"]["sourceUrl"] == source["source_url"]
print("确认、回读、撤销和来源授权验证通过", data)
