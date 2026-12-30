use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};

#[test]
fn passes_all_network_database_compatibility_fixtures() {
    for (module, source, summary) in [
        (
            "http.client",
            include_str!("../../../tests/cpython/test_http_client.py"),
            "Results: 9 passed, 0 failed, 0 skipped",
        ),
        (
            "sqlite3",
            include_str!("../../../tests/cpython/test_sqlite3.py"),
            "Results: 2 passed, 0 failed, 0 skipped",
        ),
    ] {
        let output = run(source);
        assert!(
            output.status.success(),
            "{module} fixture failed:\n{}",
            diagnostic(&output)
        );
        assert!(
            text(&output.stdout).contains(summary),
            "{module} summary missing:\n{}",
            diagnostic(&output)
        );
        assert_eq!(text(&output.stderr), "", "{module}");
    }
}

#[test]
fn sends_and_parses_a_real_loopback_http_exchange() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback server");
    let port = listener.local_addr().expect("loopback address").port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept HTTP request");
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .expect("set server timeout");
        let mut request = Vec::new();
        let mut buffer = [0_u8; 1024];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let count = stream.read(&mut buffer).expect("read HTTP request");
            assert_ne!(count, 0, "client closed before sending headers");
            request.extend_from_slice(&buffer[..count]);
        }
        let request = String::from_utf8(request).expect("ASCII HTTP request");
        assert!(request.starts_with("GET /health HTTP/1.1\r\n"));
        assert!(request.to_ascii_lowercase().contains("x-kipferl: yes\r\n"));
        stream
            .write_all(
                b"HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\nX-Test: value\r\n\r\n4\r\nrust\r\n8\r\n-http-ok\r\n0\r\n\r\n",
            )
            .expect("write HTTP response");
    });

    let output = run(&format!(
        concat!(
            "import http.client as http, io\n",
            "connection = http.HTTPConnection('127.0.0.1', {port}, 2)\n",
            "connection.request('GET', '/health', None, {{'X-Kipferl': 'yes'}})\n",
            "response = connection.getresponse()\n",
            "assert response.status == 201 and response.reason == 'Created'\n",
            "assert response.getheader('X-Test') == 'value'\n",
            "assert isinstance(response, io.BufferedIOBase) and response.readable()\n",
            "assert response.read(5) == b'rust-'\n",
            "assert response.read() == b'http-ok' and response.read() == b''\n",
            "connection.close()\n",
        ),
        port = port,
    ));
    server.join().expect("loopback server completed");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn a_response_is_a_file_with_lines() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback server");
    let port = listener.local_addr().expect("loopback address").port();
    let server = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().expect("accept HTTP request");
            let mut buffer = [0_u8; 1024];
            let _ = stream.read(&mut buffer).expect("read HTTP request");
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\none\ntwo\nab")
                .expect("write HTTP response");
        }
    });
    let output = run(&format!(
        "import http.client
def response():
    connection = http.client.HTTPConnection('127.0.0.1', {port}, 2)
    connection.request('GET', '/')
    return connection.getresponse()
with response() as lines:
    print(lines.readline(2), lines.readline(), list(lines), lines.read(), lines.closed)
print(lines.closed, lines.read())
print(response().readlines())
"
    ));
    server.join().expect("loopback server completed");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        text(&output.stdout),
        "b'on' b'e\\n' [b'two\\n', b'ab'] b'' False\nTrue b''\n[b'one\\n', b'two\\n', b'ab']\n"
    );
}

#[test]
fn sends_text_bodies_as_latin_1() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback server");
    let port = listener.local_addr().expect("loopback address").port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept HTTP request");
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .expect("set server timeout");
        let mut request = Vec::new();
        let mut buffer = [0_u8; 1024];
        while !request.ends_with(b"\r\n\r\ncaf\xe9") {
            let count = stream.read(&mut buffer).expect("read HTTP request");
            assert_ne!(count, 0, "client closed before sending the Latin-1 body");
            request.extend_from_slice(&buffer[..count]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
            .expect("write HTTP response");
    });
    let output = run(&format!(
        concat!(
            "import http.client\n",
            "connection = http.client.HTTPConnection('127.0.0.1', {port}, 2)\n",
            "try:\n",
            "    connection.request('POST', '/', '€')\n",
            "except ValueError as error:\n",
            "    print(error)\n",
            "connection.request('POST', '/', 'café')\n",
            "print(connection.getresponse().status)\n",
        ),
        port = port,
    ));
    server.join().expect("loopback server completed");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        text(&output.stdout),
        "Body is not valid Latin-1. Use body.encode('utf-8') if you want to send it encoded in UTF-8.\n200\n"
    );
}

#[test]
fn divides_a_body_into_chunks_only_when_asked() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback server");
    let port = listener.local_addr().expect("loopback address").port();
    let server = std::thread::spawn(move || {
        [&b"\r\n\r\n5\r\nhello\r\n0\r\n\r\n"[..], b"\r\n\r\nhello"].map(|ending| {
            let (mut stream, _) = listener.accept().expect("accept HTTP request");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .expect("set server timeout");
            let mut request = Vec::new();
            let mut buffer = [0_u8; 1024];
            while !request.ends_with(ending) {
                let count = stream.read(&mut buffer).expect("read HTTP request");
                assert_ne!(count, 0, "client closed after {:?}", text(&request));
                request.extend_from_slice(&buffer[..count]);
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .expect("write HTTP response");
            text(&request).to_lowercase()
        })
    });
    let output = run(&format!(
        concat!(
            "import http.client\n",
            "chunked = {{'Transfer-Encoding': 'chunked'}}\n",
            "for headers in (chunked, {{}}):\n",
            "    connection = http.client.HTTPConnection('127.0.0.1', {port}, 2)\n",
            "    connection.request('POST', '/', b'hello', headers, encode_chunked=True)\n",
            "    print(connection.getresponse().status)\n",
            "for options in ({{}}, {{'encode_chunked': False}}):\n",
            "    try:\n",
            "        connection.request('POST', '/', b'1\\r\\na\\r\\n0\\r\\n\\r\\n', chunked, **options)\n",
            "    except NotImplementedError as error:\n",
            "        print(error)\n",
        ),
        port = port,
    ));
    let [chunked, plain] = server.join().expect("loopback server completed");
    assert!(output.status.success(), "{}", diagnostic(&output));
    let refused = "Kipferl divides a chunked body itself: pass the whole body with \
                   encode_chunked=True and 'Transfer-Encoding': 'chunked' only\n";
    assert_eq!(
        text(&output.stdout),
        format!("200\n200\n{refused}{refused}")
    );
    assert!(
        chunked.contains("transfer-encoding: chunked\r\n") && !chunked.contains("content-length")
    );
    assert!(plain.contains("content-length: 5\r\n") && !plain.contains("transfer-encoding"));
}

#[test]
fn closes_sqlite_connections_when_the_program_ends() {
    let directory =
        std::env::temp_dir().join(format!("kipferl-sqlite-exit-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("create database directory");
    let path = directory.join("data.db");
    let source = |ending: &str| {
        format!(
            concat!(
                "import sqlite3\n",
                "connection = sqlite3.connect({path:?})\n",
                "connection.execute('CREATE TABLE IF NOT EXISTS t (x)')\n",
                "print(connection.execute('SELECT count(*) FROM t').fetchone())\n",
                "connection.execute('INSERT INTO t VALUES (1)')\n",
                "{ending}\n",
            ),
            path = path.to_string_lossy(),
            ending = ending,
        )
    };
    let mut results = Vec::new();
    for ending in [
        "pass",
        "raise SystemExit(3)",
        "raise KeyError('stop')",
        "pass",
    ] {
        let output = run(&source(ending));
        let files: Vec<_> = std::fs::read_dir(&directory)
            .expect("list database directory")
            .map(|entry| entry.expect("directory entry").file_name())
            .collect();
        results.push((text(&output.stdout), files));
    }
    let _ = std::fs::remove_dir_all(&directory);
    for (stdout, files) in results {
        assert!(stdout.starts_with("(0,)\n"), "{stdout}");
        assert_eq!(files, ["data.db"], "SQLite left its journal");
    }
}

#[test]
fn preserves_sqlite_types_persistence_lifecycle_and_errors() {
    let path = std::env::temp_dir().join(format!(
        "kipferl-network-database-{}-{}.sqlite3",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    let source = format!(
        concat!(
            "import sqlite3\n",
            "path = {path:?}\n",
            "connection = sqlite3.connect(path)\n",
            "cursor = connection.cursor()\n",
            "cursor.execute('CREATE TABLE values_table (n INTEGER, f REAL, t TEXT, b BLOB, z TEXT)')\n",
            "cursor.execute('INSERT INTO values_table VALUES (?, ?, ?, ?, ?)', (7, 1.5, 'rust', b'bytes', None))\n",
            "connection.commit()\n",
            "cursor.close()\n",
            "connection.close()\n",
            "connection = sqlite3.connect(path)\n",
            "cursor = connection.execute('SELECT n, f, t, b, z FROM values_table')\n",
            "assert cursor.fetchone() == (7, 1.5, 'rust', b'bytes', None)\n",
            "assert cursor.fetchone() is None\n",
            "cursor.close()\n",
            "failed = False\n",
            "try:\n",
            "    cursor.fetchone()\n",
            "except sqlite3.ProgrammingError:\n",
            "    failed = True\n",
            "assert failed\n",
            "connection.close()\n",
        ),
        path = path.to_string_lossy(),
    );
    let output = run(&source);
    let _ = std::fs::remove_file(&path);
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stderr), "");
}
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run(source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .output()
        .expect("run Rust PocketPy runtime")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn diagnostic(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    )
}
