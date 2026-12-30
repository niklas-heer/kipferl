use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn parses_and_serializes_supported_configuration_formats() {
    let output = run(concat!(
        "import configparser, csv, io, json, kdl, toml, tomllib, yaml\n",
        "from xml.etree.ElementTree import ElementTree, fromstring, parse, tostring\n",
        "data = {'name': 'kipferl', 'enabled': True, 'ports': [80, 443], 'nested': {'greeting': 'Grüß dich'}}\n",
        "assert json.loads(json.dumps(data)) == data\n",
        "assert yaml.loads(yaml.dumps(data)) == data\n",
        "toml_data = toml.loads(toml.dumps(data))\n",
        "assert toml_data == data and tomllib.loads(toml.dumps(data)) == data\n",
        "rows = list(csv.reader(['name,value', 'kipferl,6']))\n",
        "assert rows == [['name', 'value'], ['kipferl', '6']]\n",
        "config = configparser.ConfigParser()\n",
        "config.read_string('[server]\\nenabled=yes\\nport=443\\n')\n",
        "assert config.getboolean('server', 'enabled') and config.getint('server', 'port') == 443\n",
        "root = fromstring('<config enabled=\"true\"><name>kipferl</name></config>')\n",
        "assert root.attrib['enabled'] == 'true' and list(root)[0].text == 'kipferl'\n",
        "assert 'kipferl' in tostring(root, 'unicode') and ElementTree(root).getroot() is root\n",
        "document = kdl.loads('(config)package (name)kipferl version=(major)6 {\\n  feature yaml enabled=#true\\n}\\n')\n",
        "node = document[0]\n",
        "assert node['name'] == 'package' and node['type'] == 'config'\n",
        "assert node['entries'][0] == {'name': None, 'type': 'name', 'value': 'kipferl'}\n",
        "assert node['entries'][1] == {'name': 'version', 'type': 'major', 'value': 6}\n",
        "assert node['children'][0]['entries'][1]['value'] is True\n",
        "assert kdl.loads(kdl.dumps(document)) == document\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn reads_and_writes_yaml_toml_and_kdl_files() {
    let directory = TemporaryDirectory::new("files");
    let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .current_dir(&directory.path)
        .args([
            "-c",
            concat!(
                "import configparser, json, kdl, toml, yaml\n",
                "from xml.etree.ElementTree import ElementTree, fromstring, parse\n",
                "data = {'name': 'kipferl', 'count': 3}\n",
                "with open('settings.json', 'w') as stream:\n",
                "    json.dump(data, stream)\n",
                "with open('settings.json') as stream:\n",
                "    assert json.load(stream) == data\n",
                "yaml.dump(data, 'settings.yaml')\n",
                "assert yaml.load('settings.yaml') == data\n",
                "toml.dump(data, 'settings.toml')\n",
                "assert toml.load('settings.toml') == data\n",
                "document = [kdl.node('package', [kdl.argument('kipferl'), kdl.property('count', 3)])]\n",
                "kdl.dump(document, 'settings.kdl')\n",
                "assert kdl.load('settings.kdl') == document\n",
                "ElementTree(fromstring('<config><name>kipferl</name></config>')).write('settings.xml')\n",
                "assert parse('settings.xml').getroot().tag == 'config'\n",
                "with open('settings.ini', 'w') as stream:\n",
                "    stream.write('[app]\\nname = kipferl\\n')\n",
                "config = configparser.ConfigParser()\n",
                "assert config.read('settings.ini') == ['settings.ini'] and config.get('app', 'name') == 'kipferl'\n",
                "with open('stream.yaml', 'w') as stream:\n",
                "    yaml.safe_dump(data, stream)\n",
                "with open('stream.yaml', 'r') as stream:\n",
                "    assert yaml.safe_load(stream.read()) == data\n",
            ),
        ])
        .output()
        .expect("run config format file I/O script");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stderr), "");
    for name in [
        "settings.json",
        "settings.yaml",
        "settings.toml",
        "settings.kdl",
        "settings.xml",
        "settings.ini",
        "stream.yaml",
    ] {
        assert!(directory.path.join(name).is_file(), "missing {name}");
    }
}

/// The conformance suite has no `PyYAML`, so this test records where `yaml`
/// differs from it on purpose or for now. Compared with `PyYAML` 6.0.5.
#[test]
fn keeps_the_known_yaml_differences_from_pyyaml() {
    let output = run(concat!(
        "import yaml\n",
        // YAML 1.2 has fewer words for booleans. PyYAML: True, False.
        "assert yaml.safe_load('[yes, off]') == ['yes', 'off']\n",
        // YAML 1.2 has no dates. PyYAML: datetime.date(2024, 1, 2).
        "assert yaml.safe_load('2024-01-02') == '2024-01-02'\n",
        // Octal and base 60 numbers and 1e3. PyYAML: 8, 90, '1e3'.
        "assert yaml.safe_load('[010, 1:30, 1e3]') == ['010', '1:30', 1000.0]\n",
        // PyYAML would read these back as True and as a date, so it adds quotes.
        "assert yaml.safe_dump({'a': 'yes', 'b': '2024-01-02'}) == 'a: yes\\nb: 2024-01-02\\n'\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stderr), "");
}

/// The expected values come from `PyYAML` 6.0.5.
#[test]
fn keeps_the_last_of_several_equal_yaml_keys() {
    let output = run(concat!(
        "import yaml\n",
        "print(yaml.safe_load('a: 1\\nb: 2\\na: 3\\n'))\n",
        "print(yaml.safe_load('- [1, {b: 1, b: {c: 2, c: 3}}]\\n'))\n",
        "print(yaml.safe_load('~: 1\\nnull: 2\\n1: a\\n1: b\\n'))\n",
        "print(yaml.safe_load('x: &b {k: 1, j: 2}\\ny:\\n  <<: *b\\n  k: 5\\n  k: 6\\n'))\n",
        "try:\n",
        "    yaml.safe_load('a: !unknown 1')\n",
        "except ValueError as error:\n",
        "    print(error)\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        text(&output.stdout),
        concat!(
            "{'a': 3, 'b': 2}\n",
            "[[1, {'b': {'c': 3}}]]\n",
            "{None: 2, 1: 'b'}\n",
            "{'x': {'k': 1, 'j': 2}, 'y': {'k': 6, 'j': 2}}\n",
            "unsupported YAML value: unknown tag\n",
        )
    );
}

#[test]
fn writes_keys_that_are_not_text() {
    let output = run(concat!(
        "import toml, yaml\n",
        "print(repr(yaml.safe_dump({2: 'b', 1: {True: [None]}})))\n",
        "print(repr(yaml.safe_dump({None: 1, 'x': 2, 1.5: {'1': 3}})))\n",
        "print(yaml.safe_load(yaml.safe_dump({1: 'a', '1': 'b', False: [{None: 1}]})))\n",
        "for value in ({1: 2}, {'a': [{None: 1}]}):\n",
        "    try:\n",
        "        toml.dumps(value)\n",
        "    except TypeError as error:\n",
        "        print(error)\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        text(&output.stdout),
        concat!(
            "'1:\\n  true:\\n  - null\\n2: b\\n'\n",
            "\"null: 1\\nx: 2\\n1.5:\\n  '1': 3\\n\"\n",
            "{1: 'a', '1': 'b', False: [{None: 1}]}\n",
            "TOML keys must be str, not int\n",
            "TOML keys must be str, not NoneType\n",
        )
    );
}

#[test]
fn reports_invalid_or_unsupported_configuration_data() {
    let output = run(concat!(
        "import kdl, toml, yaml\n",
        "def must_fail(operation):\n",
        "    try:\n",
        "        operation()\n",
        "    except Exception:\n",
        "        return\n",
        "    raise AssertionError('operation unexpectedly succeeded')\n",
        "must_fail(lambda: yaml.loads('items: [1, 2'))\n",
        "must_fail(lambda: toml.loads('name ='))\n",
        "must_fail(lambda: toml.dumps({'missing': None}))\n",
        "must_fail(lambda: kdl.loads('node {'))\n",
        "must_fail(lambda: kdl.dumps({'name': 'not-a-document'}))\n",
        "must_fail(lambda: kdl.dumps([{'name': 'node', 'entries': [{'value': []}]}]))\n",
    ));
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

struct TemporaryDirectory {
    path: PathBuf,
}

impl TemporaryDirectory {
    #[expect(
        clippy::expect_used,
        reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
    )]
    fn new(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kipferl-config-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create temporary directory");
        Self { path }
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
