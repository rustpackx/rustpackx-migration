//! Checks the pages in `docs`: their place in the menu, their titles, their links, and whether
//! their examples are tested.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

/// Links to this repository, for the pages that are also on crates.io and docs.rs.
const REPOSITORY: [&str; 2] = [
    "https://github.com/rustpackx/rustpackx-migration/blob/main/",
    "https://github.com/rustpackx/rustpackx-migration/tree/main/",
];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.replace("\r\n", "\n")
}

/// The files with this extension in a folder and the folders in it.
fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            found.extend(files(&path, extension));
        } else if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// The name of a file as in a link from `docs`: `migrations/rollback.md`.
fn name(path: &Path) -> String {
    let path = path.strip_prefix(root().join("docs")).expect("in docs");
    path.to_string_lossy().replace('\\', "/")
}

/// The text without blocks of code.
fn prose(text: &str) -> String {
    let mut in_code = false;
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
        } else if !in_code {
            lines.push(line);
        }
    }
    assert!(!in_code, "a block of code does not end");
    lines.join("\n")
}

/// The anchors that GitHub makes for the headings.
fn anchors(text: &str) -> Vec<String> {
    let text = prose(text);
    let headings = text.lines().filter(|line| line.starts_with('#'));
    headings
        .map(|heading| {
            let title = heading.trim_start_matches('#').trim().to_lowercase();
            let kept = title
                .chars()
                .filter(|c| c.is_alphanumeric() || " -_".contains(*c));
            kept.collect::<String>().replace(' ', "-")
        })
        .collect()
}

fn links(text: &str) -> Vec<String> {
    let text = prose(text);
    let after = text.split("](").skip(1);
    after
        .map(|rest| rest.split(')').next().unwrap_or_default().to_owned())
        .collect()
}

/// `a/b/../c` is `a/c`.
fn resolve(path: &Path) -> PathBuf {
    let mut resolved = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            resolved.pop();
        } else {
            resolved.push(part);
        }
    }
    resolved
}

#[test]
fn every_page_is_in_the_menu() {
    let docs = root().join("docs");
    let mut pages = files(&docs, "md")
        .iter()
        .map(|p| name(p))
        .collect::<Vec<_>>();
    let mut menu = vec!["index.md".to_owned()];
    for file in files(&docs, "json") {
        let content: Value = serde_json::from_str(&read(&file)).expect("JSON");
        let folder = file.parent().expect("a folder");
        for page in content["pages"].as_array().expect("pages") {
            let page = page.as_str().expect("a text");
            if page.starts_with("---") {
                continue;
            }
            let path = folder.join(page);
            if path.is_dir() {
                assert!(path.join("meta.json").is_file(), "{page} has no menu");
            } else {
                menu.push(name(&path.with_extension("md")));
            }
        }
    }
    pages.sort();
    menu.sort();
    assert_eq!(menu, pages);
}

#[test]
fn every_page_has_a_title_and_a_description() {
    for path in files(&root().join("docs"), "md") {
        let text = read(&path);
        let page = name(&path);
        let (head, body) = text
            .strip_prefix("---\n")
            .and_then(|text| text.split_once("\n---\n"))
            .unwrap_or_else(|| panic!("{page} has no head"));
        let head: BTreeMap<_, _> = head.lines().filter_map(|l| l.split_once(": ")).collect();
        assert!(!head["description"].is_empty(), "{page}");
        let title = body.trim_start().lines().next().expect("a title");
        if page == "index.md" {
            assert_eq!(title, "# rustpackx-migration");
        } else {
            assert_eq!(title, format!("# {}", head["title"]), "{page}");
        }
    }
}

#[test]
fn every_link_works() {
    let mut pages = files(&root().join("docs"), "md");
    pages.extend(["CHANGELOG.md", "PARITY.md", "README.md"].map(|file| root().join(file)));
    let mut broken = Vec::new();
    let mut checked = 0;
    for page in pages {
        let text = read(&page);
        for link in links(&text) {
            let (file, anchor) = link.split_once('#').unwrap_or((&link, ""));
            let in_repository = REPOSITORY.iter().find_map(|start| file.strip_prefix(start));
            let target = match in_repository {
                Some(file) => root().join(file),
                None if file.contains("://") => continue,
                None if file.is_empty() => page.clone(),
                None => resolve(&page.parent().expect("a folder").join(file)),
            };
            checked += 1;
            let anchor_works = || anchors(&read(&target)).iter().any(|a| a == anchor);
            if !target.exists() || !(anchor.is_empty() || anchor_works()) {
                broken.push(format!("{}: {link}", page.display()));
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
    assert!(checked > 150, "found only {checked} links");
}

/// `src/documentation.rs` gives the examples to `cargo test --doc`.
#[test]
fn every_example_is_tested() {
    let list = read(&root().join("src/documentation.rs"));
    for path in files(&root().join("docs"), "md") {
        let has_example = read(&path).lines().any(|line| line == "```rust");
        let entry = format!("\"../docs/{}\"", name(&path));
        assert_eq!(list.contains(&entry), has_example, "{}", name(&path));
    }
}
