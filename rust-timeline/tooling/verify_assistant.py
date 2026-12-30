"""仅用隔离目录、模拟模型和本机 stdio。python verify_assistant.py EXE .\verify-out"""
import http.server
import json
import os
import pathlib
import subprocess
import sys
import threading
import uuid

exe, base = map(pathlib.Path, sys.argv[1:3])
root = base.resolve() / ("test-" + str(uuid.uuid4()))
root.mkdir(parents=True)
command = [str(exe.resolve()), "--data-dir", str(root)]
env = dict(os.environ, TEMP=str(root), TMP=str(root), SUPER_TIMELINE_MODEL="fixture",
           SUPER_TIMELINE_API_STYLE="responses", SUPER_TIMELINE_API_KEY="")
requests = []


def encode(data):
    return json.dumps(data, ensure_ascii=False)


def local(name, args=None):
    p = subprocess.run(command + [name, "-"], input=encode(args or {}), text=True,
                       encoding="utf-8", env=env, capture_output=True, timeout=15)
    assert not p.returncode, p.stderr
    return json.loads(p.stdout)


def rpc(method, payload, i=None):
    data = dict(jsonrpc="2.0", method=method, params=payload)
    if i is not None:
        data["id"] = i
    child.stdin.write(encode(data) + "\n")
    child.stdin.flush()
    if i is not None:
        while True:
            raw = child.stdout.readline()
            assert raw, "MCP 服务意外退出"
            response = json.loads(raw)
            if response.get("id") == i:
                assert "result" in response, response
                return response["result"]


def tool(name, args, i):
    result = rpc("tools/call", {"name": name, "arguments": args}, i)
    assert not result.get("isError"), result
    return result["structuredContent"]


class Model(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        payload = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        requests.append(payload)
        assert self.path == "/v1/responses" and payload["store"] is False
        if len(requests) == 1:
            output = [{"type": "function_call", "name": "get_progress",
                       "call_id": "fixture", "arguments": encode({"plan_id": pid})}]
        else:
            text = {2: "第一周尚未记录。", 3: "计划摘要：周六观影，执行情况待记录。",
                    4: "继续保留原计划。"}[len(requests)]
            output = [{"type": "message", "content": [{"type": "output_text", "text": text}]}]
        data = encode({"status": "completed", "output": output}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


child = subprocess.Popen(command + ["mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         text=True, encoding="utf-8", env=env)
watchdog = threading.Timer(35, child.kill)
watchdog.start()
try:
    info = rpc("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
               "clientInfo": {"name": "local-test", "version": "1.0"}}, 1)
    rpc("notifications/initialized", {})
    tools = rpc("tools/list", {}, 2)["tools"]
    names = {t["name"] for t in tools}
    assert len(tools) == 7 and names == {"get_plan", "find_free_slots", "get_progress",
                                       "propose_changes", "session_resume", "session_sync",
                                       "source_update"}, names
    source = {"source": "外部对话测试", "external_id": "thread-1", "coverage": "full",
              "messages": [{"role": "user", "id": "1", "text": "星期六安排观影。"},
                           {"role": "assistant", "id": "2", "text": "好，计划已拟好。"}]}
    sid = tool("session_sync", source, 3)["session_id"]
    assert tool("session_sync", source, 4)["added"] == 0
    draft = tool("propose_changes", {"session_id": sid, "new_plan": {"name": "观影"},
                 "operations": [{"op": "add_session", "title": "第一周",
                 "start": "2027-01-02T19:00", "end": "2027-01-02T21:00"}]}, 5)
    assert not (root / "workspace.json").exists()
    assert rpc("tools/call", {"name": "confirm", "arguments": {"draft_id": draft["draft_id"]}}, 6)["isError"]
    local("confirm", {"draft_id": draft["draft_id"]})
    pid = draft["preview"]["plan_id"]
    assert tool("get_progress", {"plan_id": pid}, 7)["counts"]["unrecorded"] == 1
    assert pid in tool("session_resume", {"session_id": sid}, 8)["plan_ids"]
    print("MCP 会话、7 个工具、本地确认与回读通过", info["protocolVersion"], flush=True)
finally:
    child.stdin.close()
    try:
        child.wait(timeout=5)
    finally:
        watchdog.cancel()
        if child.poll() is None:
            child.kill()
assert child.returncode == 0
with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Model) as server:
    env["SUPER_TIMELINE_BASE_URL"] = f"http://127.0.0.1:{server.server_port}/v1"
    threading.Thread(target=server.serve_forever, daemon=True).start()
    chat = local("chat", {"session_id": sid, "text": "第一周完成了吗？"})
    assert chat["session_id"] != sid
    assert "星期六安排观影" in requests[0]["input"][0]["content"]
    assert json.loads(requests[1]["input"][-1]["output"])["counts"]["unrecorded"] == 1
    key = {"session_id": chat["session_id"]}
    first = local("session_summarize", key)
    assert first["model_summarized_through"] == 2
    assert local("session_summarize", key) == first and len(requests) == 3
    local("chat", dict(key, text="先不动。"))
    assert "执行情况待记录" in requests[3]["input"][0]["content"]
    detail = local("session_read", key)
    assert len(detail["messages"]) == 4 and detail["continued_from"] == sid
    assert len(local("session_read", {"session_id": sid})["messages"]) == 2
    assert len(local("session_list", {"plan_id": pid})) == 2
    server.shutdown()
print("外部会话转入本机、工具调用、摘要增量、重开续聊通过", root)
