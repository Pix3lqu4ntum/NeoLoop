//! `neoloop --mcp` driven as a client would: JSON-RPC messages on the standard
//! streams of the real binary.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use serde_json::{Value, json};

struct Client {
    server: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    last_id: u64,
}

impl Client {
    fn start() -> Self {
        let mut server = Command::new(env!("CARGO_BIN_EXE_neoloop"))
            .arg("--mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the server starts");
        let input = server.stdin.take();
        let output = BufReader::new(server.stdout.take().expect("piped"));
        let mut client = Self {
            server,
            input,
            output,
            last_id: 0,
        };
        let answer = client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "1"},
            }),
        );
        assert_eq!(answer["result"]["serverInfo"]["name"], "neoloop");
        client.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client
    }

    fn send(&mut self, message: Value) {
        let input = self.input.as_mut().expect("open");
        writeln!(input, "{message}").expect("sent");
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.last_id += 1;
        let id = self.last_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            let read = self.output.read_line(&mut line).expect("readable");
            assert!(read > 0, "the server closed its output");
            let message: Value = serde_json::from_str(&line).expect("only JSON on stdout");
            if message["id"] == id {
                return message;
            }
        }
    }

    /// The text of a tool result, `Err` when the tool refused.
    fn call(&mut self, tool: &str, arguments: Value) -> Result<String, String> {
        let answer = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        let result = &answer["result"];
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("not a tool result: {answer}"))
            .to_owned();
        if result["isError"] == true {
            Err(text)
        } else {
            Ok(text)
        }
    }

    fn ok(&mut self, tool: &str, arguments: Value) -> String {
        self.call(tool, arguments)
            .unwrap_or_else(|error| panic!("{tool} refused: {error}"))
    }

    fn refused(&mut self, tool: &str, arguments: Value) -> String {
        match self.call(tool, arguments) {
            Ok(text) => panic!("{tool} was accepted: {text}"),
            Err(error) => error,
        }
    }

    fn model(&mut self) -> Value {
        serde_json::from_str(&self.ok("get_model", json!({}))).expect("JSON")
    }

    /// Closing the input ends the server.
    fn stop(mut self) {
        drop(self.input.take());
        assert!(self.server.wait().expect("waited").success());
    }
}

/// A new directory, removed with its content when dropped.
struct Directory(PathBuf);

impl Directory {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("neoloop-mcp-{name}-{}", std::process::id()));
        fs::create_dir(&path).expect("a new temporary directory");
        Self(path)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().expect("UTF-8").to_owned()
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shop(client: &mut Client) {
    client.ok(
        "create_entity",
        json!({"name": "Client", "attributes": [
            {"name": "id_client", "type": "counter", "identifier": true},
            {"name": "nom", "type": "variable", "length": 80},
        ]}),
    );
    client.ok("create_entity", json!({"name": "Commande"}));
    client.ok(
        "add_attribute",
        json!({"owner": "commande", "attribute":
            {"name": "id_commande", "type": "counter", "identifier": true}}),
    );
    client.ok(
        "add_association",
        json!({"name": "Passe", "legs": [
            {"entity": "Client", "cardinality": "0,n"},
            {"entity": "Commande", "cardinality": "1,1"},
        ]}),
    );
}

#[test]
fn a_session_models_and_exports() {
    let directory = Directory::new("session");
    let mut client = Client::start();

    let tools = client.request("tools/list", json!({}));
    let mut names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name"))
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "add_association",
            "add_attribute",
            "auto_layout",
            "create_entity",
            "delete",
            "export_sql",
            "generate_mld",
            "get_model",
            "new_model",
            "open_model",
            "rename",
            "save_model",
        ]
    );

    shop(&mut client);
    let model = client.model();
    assert_eq!(model["entities"].as_array().expect("list").len(), 2);
    assert_eq!(model["associations"][0]["legs"][1]["cardinality"], "1,1");
    assert_eq!(model["unsaved_changes"], true);
    assert_ne!(model["entities"][0]["x"], model["entities"][1]["x"]);

    client.ok("auto_layout", json!({}));
    let laid_out = client.model();
    assert_ne!(laid_out["entities"][0]["x"], model["entities"][0]["x"]);
    assert!(client.ok("auto_layout", json!({})).contains("already"));
    assert_eq!(client.model(), laid_out);

    let mld: Value = serde_json::from_str(&client.ok("generate_mld", json!({}))).expect("JSON");
    assert_eq!(mld["tables"][1]["foreign_keys"][0]["table"], "Client");

    let sql = directory.path("shop.sql");
    let script = client.ok("export_sql", json!({"path": sql}));
    assert!(script.contains("CREATE TABLE \"Commande\""));
    assert_eq!(fs::read_to_string(&sql).expect("written"), script);
    // A file written by this server may be replaced.
    client.ok("export_sql", json!({"path": sql}));

    client.ok(
        "rename",
        json!({"kind": "attribute", "name": "nom", "new_name": "raison_sociale"}),
    );
    client.ok("delete", json!({"kind": "association", "name": "Passe"}));
    let model = client.model();
    assert_eq!(
        model["entities"][0]["attributes"][1]["name"],
        "raison_sociale"
    );
    assert_eq!(model["associations"], json!([]));

    let file = directory.path("shop.neoloop.json");
    client.ok("save_model", json!({"path": file}));
    assert_eq!(client.model()["unsaved_changes"], false);
    client.ok("new_model", json!({}));
    client.ok("open_model", json!({"path": file}));
    assert_eq!(client.model()["entities"][0]["name"], "Client");
    client.stop();
}

#[test]
fn merise_rules_are_tool_errors_and_change_nothing() {
    let mut client = Client::start();
    shop(&mut client);
    let before = client.model();

    let error = client.refused("create_entity", json!({"name": "client"}));
    assert!(error.contains("already used"), "{error}");
    // The attribute name is taken: the entity is not created either.
    let error = client.refused(
        "create_entity",
        json!({"name": "Produit", "attributes": [
            {"name": "reference", "type": "counter", "identifier": true},
            {"name": "nom", "type": "variable"},
        ]}),
    );
    assert!(error.contains("`nom`"), "{error}");
    let error = client.refused(
        "add_association",
        json!({"name": "Suit", "identifies": "Client", "legs": [
            {"entity": "Client", "cardinality": "0,n"},
            {"entity": "Commande", "cardinality": "0,n"},
        ]}),
    );
    assert!(error.contains("1,1"), "{error}");
    let error = client.refused(
        "add_association",
        json!({"name": "Suit", "legs": [{"entity": "Client", "cardinality": "0,n"}]}),
    );
    assert!(error.contains("two legs"), "{error}");
    let error = client.refused(
        "add_attribute",
        json!({"owner": "Passe", "attribute":
            {"name": "rang", "type": "integer", "identifier": true}}),
    );
    assert!(error.contains("no identifier"), "{error}");
    client.refused("delete", json!({"kind": "entity", "name": "Absent"}));
    assert_eq!(client.model(), before);

    client.ok("create_entity", json!({"name": "Note"}));
    let error = client.refused("generate_mld", json!({}));
    assert!(error.contains("`Note`"), "{error}");
    client.stop();
}

#[test]
fn files_are_not_overwritten_unless_the_server_knows_them() {
    let directory = Directory::new("files");
    let mut client = Client::start();
    shop(&mut client);

    for name in ["other.neoloop.json", "other.sql"] {
        fs::write(directory.path(name), "precious").expect("written");
    }
    for (tool, name) in [
        ("save_model", "other.neoloop.json"),
        ("export_sql", "other.sql"),
    ] {
        let error = client.refused(tool, json!({"path": directory.path(name)}));
        assert!(error.contains("not opened by this server"), "{error}");
        assert_eq!(
            fs::read_to_string(directory.path(name)).expect("kept"),
            "precious"
        );
    }
    for path in [
        directory.path("model.json"),
        directory.path(".neoloop.json"),
        "model.neoloop.json".to_owned(),
    ] {
        client.refused("save_model", json!({"path": path}));
        client.refused("open_model", json!({"path": path, "discard_unsaved": true}));
    }
    client.refused("export_sql", json!({"path": directory.path("script.sh")}));

    let file = directory.path("a.neoloop.json");
    client.ok("save_model", json!({"path": file}));
    client.ok("create_entity", json!({"name": "Produit"}));
    let error = client.refused("new_model", json!({}));
    assert!(error.contains("unsaved"), "{error}");
    // Another program rewrites the file, as the GUI would.
    fs::write(&file, "changed elsewhere").expect("written");
    let error = client.refused("save_model", json!({}));
    assert!(error.contains("changed by another program"), "{error}");
    assert_eq!(
        fs::read_to_string(&file).expect("kept"),
        "changed elsewhere"
    );
    client.stop();
}
