use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener},
    thread::{self, JoinHandle},
};

fn serve(responses: Vec<(&'static str, Value)>) -> (SocketAddr, JoinHandle<Vec<(String, Value)>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        responses.into_iter().map(|(status, response)| {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let (headers, body) = {
                let mut reader = BufReader::new(&mut stream);
                let mut headers = String::new();
                let mut content_length = None;
                loop {
                    let mut line = String::new();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" { break; }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        content_length = Some(value.trim().parse::<usize>().unwrap());
                    }
                    headers.push_str(&line);
                }
                let mut body = vec![0; content_length.unwrap()];
                reader.read_exact(&mut body).unwrap();
                (headers, serde_json::from_slice(&body).unwrap())
            };
            let response = response.to_string();
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
            (headers, body)
        }).collect()
    });
    (address, server)
}

fn example_tool() -> Value {
    json!({"name": "get_plan", "description": "查计划", "inputSchema": {
        "type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"],
    }})
}

#[test]
fn responses_replays_reasoning_and_results_for_each_tool_round() {
    let (address, server) = serve(vec![
        (
            "200 OK",
            json!({"status": "completed", "output": [
                {"type":"reasoning", "id":"rs_1", "summary":[], "encrypted_content":"encrypted"},
                {"type":"function_call", "call_id":"first", "name":"get_plan", "arguments":"{\"name\":\"片单\"}"},
                {"type":"function_call", "call_id":"invalid", "name":"unknown", "arguments":"{}"},
            ]}),
        ),
        (
            "200 OK",
            json!({"output": [
                {"type":"function_call", "call_id":"second", "name":"get_plan", "arguments":"{\"name\":\"出差\"}"},
            ]}),
        ),
        (
            "200 OK",
            json!({"output":[{"type":"message", "content":[
                {"type":"output_text", "text":"第四周已有一部。"},
                {"type":"output_text", "text":"要顺延到第五周吗？"},
            ]}]}),
        ),
    ]);
    let client = Client::new(
        "test-model".into(),
        ApiStyle::Responses,
        &format!("http://{address}/v1"),
        Some("test-token"),
    )
    .unwrap();
    let mut queries = Vec::new();
    let reply = client
        .run(
            CHAT_INSTRUCTIONS,
            "第三周要出差。",
            &[example_tool()],
            |name, arguments| {
                assert_eq!(name, "get_plan");
                queries.push(arguments["name"].as_str().unwrap().to_string());
                Ok(json!({ "plan_id": "1" }))
            },
        )
        .unwrap();
    assert_eq!(queries, ["片单", "出差"]);
    assert_eq!(reply, "第四周已有一部。\n要顺延到第五周吗？");

    let requests = server.join().unwrap();
    assert!(requests[0].0.starts_with("POST /v1/responses HTTP/1.1"));
    assert!(
        requests[0]
            .0
            .to_ascii_lowercase()
            .contains("authorization: bearer test-token")
    );
    let first = &requests[0].1;
    assert_eq!(first["input"][0]["content"], "第三周要出差。");
    assert_eq!(first["store"], false);
    assert_eq!(first["include"][0], "reasoning.encrypted_content");
    assert_eq!(first["tools"][0]["type"], "function");
    assert_eq!(
        first["tools"][0]["parameters"],
        example_tool()["inputSchema"]
    );
    let next_input = &requests[1].1["input"];
    assert_eq!(next_input[1]["encrypted_content"], "encrypted");
    assert_eq!(next_input[2]["call_id"], "first");
    assert_eq!(
        next_input[4],
        json!({
            "type":"function_call_output", "call_id":"first", "output":"{\"plan_id\":\"1\"}",
        })
    );
    assert_eq!(next_input[5]["call_id"], "invalid");
    assert_eq!(
        serde_json::from_str::<Value>(next_input[5]["output"].as_str().unwrap()).unwrap(),
        json!({"error":"此工具未开放。"})
    );
    assert_eq!(requests[2].1["input"][7]["call_id"], "second");
}

#[test]
fn chat_completions_replays_tool_error_with_call_id_without_auth() {
    let (address, server) = serve(vec![
        (
            "200 OK",
            json!({"choices":[{"finish_reason":"tool_calls", "message":{
                "role":"assistant", "content":null, "reasoning_content":"查询旧计划",
                "tool_calls":[{"type":"function", "id":"call_1", "function":{
                    "name":"get_plan", "arguments":"{\"name\":\"片单\"}",
                }}],
            }}]}),
        ),
        (
            "200 OK",
            json!({"choices":[{"finish_reason":"stop", "message":{
                "role":"assistant", "content":"没有找到片单。",
            }}]}),
        ),
    ]);
    let client = Client::new(
        "local-model".into(),
        ApiStyle::ChatCompletions,
        &format!("http://{address}/v1/chat/completions"),
        None,
    )
    .unwrap();
    let reply = client
        .run(
            CHAT_INSTRUCTIONS,
            "帮我查片单。",
            &[example_tool()],
            |name, arguments| {
                assert_eq!(name, "get_plan");
                assert_eq!(arguments["name"], "片单");
                Err("没有符合的计划。".into())
            },
        )
        .unwrap();
    assert_eq!(reply, "没有找到片单。");
    let requests = server.join().unwrap();
    assert!(
        requests[0]
            .0
            .starts_with("POST /v1/chat/completions HTTP/1.1")
    );
    assert!(
        !requests[0]
            .0
            .to_ascii_lowercase()
            .contains("authorization:")
    );
    assert_eq!(requests[0].1["tools"][0]["function"]["name"], "get_plan");
    let messages = &requests[1].1["messages"];
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[2]["reasoning_content"], "查询旧计划");
    assert_eq!(messages[2]["tool_calls"][0]["id"], "call_1");
    assert_eq!(messages[3]["role"], "tool");
    assert_eq!(messages[3]["tool_call_id"], "call_1");
    assert_eq!(
        serde_json::from_str::<Value>(messages[3]["content"].as_str().unwrap()).unwrap(),
        json!({"error":"没有符合的计划。"})
    );
}

#[test]
fn summary_does_not_offer_tools_and_http_error_omits_body() {
    let (address, server) = serve(vec![(
        "401 Unauthorized",
        json!({"error":"sensitive server body"}),
    )]);
    let client = Client::new(
        "test-model".into(),
        ApiStyle::Responses,
        &format!("http://{address}/v1/"),
        None,
    )
    .unwrap();
    let error = client
        .run(
            SUMMARY_INSTRUCTIONS,
            "旧摘要和新对话",
            &[],
            |_, _| unreachable!(),
        )
        .unwrap_err();
    assert_eq!(error, "模型服务返回 HTTP 401。");
    let requests = server.join().unwrap();
    assert!(requests[0].1.get("tools").is_none());
    assert_eq!(requests[0].1["input"][0]["content"], "旧摘要和新对话");
}
