use super::*;

/// Reads a text with these variables.
fn parse(text: &str, variables: &[(&str, &str)]) -> Result<Config> {
    Config::parse(text, &|name| find(variables, name))
}

fn find(variables: &[(&str, &str)], name: &str) -> Option<String> {
    let found = variables.iter().find(|(variable, _)| *variable == name);
    found.map(|(_, value)| (*value).to_owned())
}

#[track_caller]
fn main_connection(text: &str, variables: &[(&str, &str)]) -> ConnectionConfig {
    let mut config = parse(text, variables).expect(text);
    config.connections.remove("main").expect("main")
}

fn sqlite() -> ConnectionConfig {
    ConnectionConfig {
        driver: "sqlite".to_owned(),
        database: "app.db".to_owned(),
        ..ConnectionConfig::default()
    }
}

/// A valid configuration, except for what the test changes in it.
fn with(connections: &[(&str, ConnectionConfig)]) -> Config {
    let connections = connections.iter().cloned();
    Config {
        connections: connections.map(|(n, c)| (n.to_owned(), c)).collect(),
        ..Config::default()
    }
}

/// Go: `TestLoadFromJSON`, `TestApplyDefaultsPreservesExisting` and `TestLogFile`.
#[test]
fn reads_everything() {
    let config = parse(
        r#"{
            "default": "primary",
            "migration_table": "app.migrations",
            "migration_dir": "db/m",
            "seeder_dir": "db/s",
            "factory_dir": "db/f",
            "log_level": "debug",
            "log_output": "both",
            "log_file": "logs/db.log",
            "something_new": [1, 2],
            "connections": {
                "primary": {
                    "driver": "postgres",
                    "host": "127.0.0.1",
                    "port": 5432,
                    "database": "shop",
                    "username": "app",
                    "password": "secret",
                    "max_open_conns": 25,
                    "max_idle_conns": 5,
                    "conn_max_lifetime": "5m",
                    "options": {"sslmode": "require"},
                    "something_new": 1
                },
                "other": {"driver": "sqlite", "database": "app.db"}
            }
        }"#,
        &[],
    )
    .expect("valid");
    let primary = ConnectionConfig {
        driver: "postgres".to_owned(),
        host: "127.0.0.1".to_owned(),
        port: 5432,
        database: "shop".to_owned(),
        username: "app".to_owned(),
        password: "secret".to_owned(),
        max_open_conns: 25,
        max_idle_conns: 5,
        conn_max_lifetime: Duration::from_secs(300),
        options: [("sslmode".to_owned(), "require".to_owned())].into(),
    };
    let expected = Config {
        connections: [
            ("other".to_owned(), sqlite()),
            ("primary".to_owned(), primary),
        ]
        .into(),
        default: Some("primary".to_owned()),
        migration_table: "app.migrations".to_owned(),
        migration_dir: "db/m".to_owned(),
        seeder_dir: "db/s".to_owned(),
        factory_dir: "db/f".to_owned(),
        log_level: "debug".to_owned(),
        log_output: "both".to_owned(),
        log_file: "logs/db.log".to_owned(),
    };
    assert_eq!(config, expected);
}

/// Go: `TestApplyDefaults`.
#[test]
fn has_defaults() {
    let expected = Config {
        connections: BTreeMap::new(),
        default: None,
        migration_table: "migrations".to_owned(),
        migration_dir: "database/migrations".to_owned(),
        seeder_dir: "database/seeders".to_owned(),
        factory_dir: "database/factories".to_owned(),
        log_level: "info".to_owned(),
        log_output: "console".to_owned(),
        log_file: "migration.log".to_owned(),
    };
    assert_eq!(parse("{}", &[]).expect("valid"), expected);
    // Empty and null are the same as nothing.
    let empty = r#"{"default": "", "migration_table": "", "log_level": null, "connections": null}"#;
    assert_eq!(parse(empty, &[]).expect("valid"), expected);
}

#[test]
fn names_can_have_upper_case() {
    let text = r#"{"Connections": {"Main": {"Driver": "mysql", "PORT": 1}}, "Default": "Main"}"#;
    let config = parse(text, &[]).expect("valid");
    assert_eq!(config.default.as_deref(), Some("Main"));
    assert_eq!(config.connections["Main"].driver, "mysql");
    assert_eq!(config.connections["Main"].port, 1);
}

/// Go: `TestLoad_PlaceholderValuesAreExact`.
#[test]
fn a_variable_is_used_exactly() {
    let text = r#"{"connections": {"main": {
        "host": "db-${REGION}.example.com",
        "port": "${PORT}",
        "password": "${PASSWORD}",
        "max_open_conns": ${MAX},
        "options": {"charset": "${CHARSET}"}
    }}}"#;
    for password in [
        "abc",
        "12345",
        "1e5",
        "true",
        "null",
        "~",
        "",
        " padded ",
        r#"a"b"#,
        r"a\b",
        r"end\",
        "it's",
        "a: b",
        "x #y",
        "a\nb",
        "<&>",
        "{}",
        "$${PORT}",
        "${PORT}",
        "p\u{e4}ssw\u{f6}rd",
    ] {
        let variables = [
            ("REGION", "eu"),
            ("PORT", " 5433 "),
            ("PASSWORD", password),
            ("MAX", "7"),
            ("CHARSET", "10"),
        ];
        let connection = main_connection(text, &variables);
        assert_eq!(connection.password, password);
        assert_eq!(connection.host, "db-eu.example.com");
        assert_eq!((connection.port, connection.max_open_conns), (5433, 7));
        assert_eq!(connection.options["charset"], "10");
    }
}

/// Go: `TestLoad_ConnMaxLifetime`.
#[test]
fn reads_the_lifetime_of_a_connection() {
    for (value, seconds) in [
        (r#""5m""#, 300),
        (r#""1h30m""#, 5400),
        ("300000000000", 300),
        (r#""300000000000""#, 300),
        (r#""${LIFETIME}""#, 90),
        (r#""""#, 0),
        ("null", 0),
        ("-1", 0),
    ] {
        let text = format!(r#"{{"connections": {{"main": {{"conn_max_lifetime": {value}}}}}}}"#);
        let connection = main_connection(&text, &[("LIFETIME", "90s")]);
        let expected = Duration::from_secs(seconds);
        assert_eq!(connection.conn_max_lifetime, expected, "{value}");
    }
}

/// Go: `TestLoad_InvalidNumbersNameTheField` and `TestLoadConfig_ReportsTheRealError`.
#[test]
fn says_what_is_wrong() {
    let not_json = "failed to parse JSON config: ";
    for (setting, expected) in [
        (
            r#""port": "abc""#,
            r#"port must be a whole number, got "abc""#,
        ),
        (r#""port": -1"#, "port must be non-negative, got -1"),
        (r#""port": 70000"#, "port is too large: 70000"),
        (
            r#""max_open_conns": 1.5"#,
            r#"max_open_conns must be a whole number, got "1.5""#,
        ),
        (
            r#""max_open_conns": -1"#,
            "max_open_conns must be non-negative, got -1",
        ),
        (
            r#""max_idle_conns": true"#,
            r#"max_idle_conns must be a whole number, got "true""#,
        ),
        (
            r#""conn_max_lifetime": "5 minutes""#,
            r#"conn_max_lifetime must be a duration such as "5m" or "30s", got "5 minutes""#,
        ),
    ] {
        let text = format!(r#"{{"connections": {{"main": {{{setting}}}}}}}"#);
        let error = parse(&text, &[]).expect_err(setting).to_string();
        assert_eq!(error, format!("{not_json}connections.main.{expected}"));
    }
    for (text, expected) in [
        (r#"{"default": 1}"#, "default must be a text"),
        (
            r#"{"connections": {"main": {"password": 12345}}}"#,
            "password must be a text",
        ),
        (r#"{"connections": []}"#, "connections must be an object"),
        (r#"{"connections": {"main": 1}}"#, "main must be an object"),
        (
            r#"{"default": "main",}"#,
            "trailing comma at line 1 column 20",
        ),
    ] {
        let error = parse(text, &[]).expect_err(text).to_string();
        assert_eq!(error, format!("{not_json}{expected}"));
    }
    let missing = r#"{"connections": {"main": {"password": "${NONE}"}}}"#;
    let error = parse(missing, &[]).expect_err("missing").to_string();
    assert!(error.ends_with("variables: NONE"), "{error}");
}

/// Go: `TestLoadSettings_IgnoresConnections`. The tool uses this for `make:migration`, directly
/// after `init`, when the variables for the database are not there yet.
#[test]
fn settings_do_not_need_the_connections() {
    let parse = |text: &str| Config::parse_settings(text, &|name| find(&[("DIR", "db/m")], name));
    let text = r#"{
        "migration_dir": "${DIR}",
        "seeder_dir": "$${DIR}",
        "Connections": {"main": {"port": ${NONE}, "password": "${NONE_EITHER}"}}
    }"#;
    let config = parse(text).expect("valid");
    assert_eq!(config.migration_dir, "db/m");
    assert_eq!(config.seeder_dir, "${DIR}");
    assert_eq!(config.connections, BTreeMap::new());

    // Everything else is still checked.
    parse(r#"{"migration_dir": "${NONE}"}"#).expect_err("a variable that is missing");
    parse(r#"{"migration_dir": "x",}"#).expect_err("not JSON");
}

/// Go: `TestLoadFromEnv*`.
#[test]
fn reads_the_environment() {
    let read = |variables: &[(&str, &str)]| Config::from_variables(&|name| find(variables, name));
    let config = read(&[
        ("GOMIGRATE_DEFAULT_CONNECTION", "primary"),
        ("GOMIGRATE_DB_DRIVER", "postgres"),
        ("GOMIGRATE_DB_HOST", "127.0.0.1"),
        ("GOMIGRATE_DB_PORT", "5432"),
        ("GOMIGRATE_DB_DATABASE", "shop"),
        ("GOMIGRATE_DB_USERNAME", "app"),
        ("GOMIGRATE_DB_PASSWORD", "secret"),
        ("GOMIGRATE_MIGRATION_TABLE", "done"),
        ("GOMIGRATE_MIGRATION_DIR", "db/m"),
        ("GOMIGRATE_SEEDER_DIR", "db/s"),
        ("GOMIGRATE_FACTORY_DIR", "db/f"),
        ("GOMIGRATE_LOG_LEVEL", "debug"),
        ("GOMIGRATE_LOG_OUTPUT", "file"),
        ("GOMIGRATE_LOG_FILE", "env.log"),
    ]);
    let primary = ConnectionConfig {
        driver: "postgres".to_owned(),
        host: "127.0.0.1".to_owned(),
        port: 5432,
        database: "shop".to_owned(),
        username: "app".to_owned(),
        password: "secret".to_owned(),
        ..ConnectionConfig::default()
    };
    let expected = Config {
        connections: [("primary".to_owned(), primary)].into(),
        default: Some("primary".to_owned()),
        migration_table: "done".to_owned(),
        migration_dir: "db/m".to_owned(),
        seeder_dir: "db/s".to_owned(),
        factory_dir: "db/f".to_owned(),
        log_level: "debug".to_owned(),
        log_output: "file".to_owned(),
        log_file: "env.log".to_owned(),
    };
    assert_eq!(config.expect("valid"), expected);

    // Docker Compose passes a variable that is not set as an empty text.
    let config = read(&[
        ("GOMIGRATE_DEFAULT_CONNECTION", ""),
        ("GOMIGRATE_DB_DRIVER", "sqlite"),
        ("GOMIGRATE_DB_PORT", ""),
        ("GOMIGRATE_DB_DATABASE", "app.db"),
        ("GOMIGRATE_LOG_LEVEL", ""),
    ]);
    let expected = Config {
        default: Some("default".to_owned()),
        ..with(&[("default", sqlite())])
    };
    assert_eq!(config.expect("valid"), expected);

    assert_eq!(read(&[]).expect("valid").connections, BTreeMap::new());
    let error = read(&[("GOMIGRATE_DB_PORT", "abc")]).expect_err("not a number");
    let expected = r#"GOMIGRATE_DB_PORT must be a whole number, got "abc""#;
    assert_eq!(error.to_string(), expected);
}

/// Go: the tests `TestValidate*`.
#[test]
fn names_every_problem() {
    let empty = ConnectionConfig::default();
    let mongo = ConnectionConfig {
        driver: "mongo".to_owned(),
        ..empty.clone()
    };
    let config = Config {
        log_level: "loud".to_owned(),
        log_output: "printer".to_owned(),
        ..with(&[("a", empty), ("b", mongo)])
    };
    let error = config.validate().expect_err("nothing is right").to_string();
    let expected = "configuration validation failed: \
        connections.a.driver is required, connections.a.host is required, \
        connections.a.database is required, \
        connections.b.driver must be one of: postgres, mysql, sqlite, sqlite3, \
        connections.b.host is required, connections.b.database is required, \
        log_level must be one of: debug, info, warn, error, \
        log_output must be one of: console, file, both";
    assert_eq!(error, expected);

    let error = Config::default().validate().expect_err("no connections");
    let expected = "configuration validation failed: at least one connection must be defined";
    assert_eq!(error.to_string(), expected);
}

#[test]
fn accepts_every_driver_and_setting() {
    for driver in ["sqlite", "sqlite3"] {
        let driver = driver.to_owned();
        let connection = ConnectionConfig { driver, ..sqlite() };
        with(&[("a", connection)]).validate().expect("no host");
    }
    for driver in ["postgres", "mysql"] {
        let mut connection = ConnectionConfig {
            driver: driver.to_owned(),
            ..sqlite()
        };
        with(&[("a", connection.clone())])
            .validate()
            .expect_err("a host is needed");
        connection.host = "127.0.0.1".to_owned();
        with(&[("a", connection)]).validate().expect(driver);
    }
    for log_level in ["debug", "info", "warn", "error"] {
        for log_output in ["console", "file", "both"] {
            let config = Config {
                log_level: log_level.to_owned(),
                log_output: log_output.to_owned(),
                ..with(&[("a", sqlite())])
            };
            config.validate().expect(log_level);
        }
    }
}

/// Go: `TestDefaultConnection`.
#[tokio::test]
async fn finds_the_default_connection() {
    let config = with(&[("b", sqlite()), ("a", sqlite())]);
    let error = config.manager().expect_err("two, and no default");
    let expected = "configuration validation failed: \
                    \"default\" must name the connection to use, one of: a, b";
    assert_eq!(error.to_string(), expected);

    let config = Config {
        default: Some("c".to_owned()),
        ..config
    };
    let error = config.manager().expect_err("there is no c");
    assert_eq!(error.to_string(), r#"connection "c": connection not found"#);

    let error = Config::default().manager().expect_err("it is checked");
    assert!(matches!(error, Error::InvalidConfig(_)), "{error}");

    // `b` is the default although `a` was added first. Its error shows that it is used.
    let broken = ConnectionConfig {
        options: [("x".to_owned(), String::new())].into(),
        ..sqlite()
    };
    let in_memory = ConnectionConfig {
        database: ":memory:".to_owned(),
        ..sqlite()
    };
    let config = Config {
        default: Some("b".to_owned()),
        ..with(&[("a", in_memory), ("b", broken.clone())])
    };
    let manager = config.manager().expect("valid");
    let error = manager.default_connection().await.expect_err("broken");
    assert!(error.to_string().starts_with(r#"connection "b": "#));
    let manager = with(&[("only", broken)]).manager().expect("valid");
    let error = manager.default_connection().await.expect_err("broken");
    assert!(error.to_string().starts_with(r#"connection "only": "#));
}

/// Go: `TestLoadFileNotFound` and `TestLoadUnsupportedFormat`.
#[test]
fn reads_only_json_files() {
    let folder = std::env::temp_dir().join("rustpackx-migration-config");
    std::fs::create_dir_all(&folder).expect("a folder");
    let error = Config::load(folder.join("none.json")).expect_err("no file");
    assert!(
        matches!(&error, Error::ReadConfig { source, .. }
            if source.kind() == std::io::ErrorKind::NotFound),
        "{error:?}"
    );

    for (name, valid) in [("a.json", true), ("b.JSON", true), ("c.yaml", false)] {
        let path = folder.join(name);
        std::fs::write(&path, "{}").expect("a file");
        assert_eq!(Config::load(&path).is_ok(), valid, "{name}");
        assert_eq!(Config::load_settings(&path).is_ok(), valid, "{name}");
    }
    let error = Config::load(folder.join("c.yaml")).expect_err("YAML");
    let expected = "unsupported config file format: ";
    assert!(error.to_string().starts_with(expected), "{error}");
    std::fs::remove_dir_all(folder).expect("remove the folder");
}
