mod common;

use common::{catalog_of, package};
use squall::deps::resolve;
use squall::ident::VersionId;

fn id(text: &str) -> VersionId {
    text.parse().unwrap()
}

fn ids(list: &[VersionId]) -> Vec<String> {
    list.iter().map(|id| id.to_string()).collect()
}

#[test]
fn dependencies_first() {
    let catalog = catalog_of(vec![
        package("O", "A", &[("1.0.0", &["O-B-1.0.0"])]),
        package("O", "B", &[("1.0.0", &["O-C-1.0.0"])]),
        package("O", "C", &[("1.0.0", &[])]),
    ]);
    let result = resolve(&catalog, &[id("O-A-1.0.0")], &[]);
    assert_eq!(
        ids(&result.install),
        ["O-C-1.0.0", "O-B-1.0.0", "O-A-1.0.0"]
    );
    assert!(result.missing.is_empty());
}

#[test]
fn dependency_cycle() {
    let catalog = catalog_of(vec![
        package("O", "A", &[("1.0.0", &["O-B-1.0.0"])]),
        package("O", "B", &[("1.0.0", &["O-A-1.0.0"])]),
    ]);
    let result = resolve(&catalog, &[id("O-A-1.0.0")], &[]);
    assert_eq!(result.install.len(), 2);
}

#[test]
fn missing_dependency() {
    let catalog = catalog_of(vec![package("O", "A", &[("1.0.0", &["Gone-Thing-1.0.0"])])]);
    let result = resolve(&catalog, &[id("O-A-1.0.0"), id("O-Vanished-2.0.0")], &[]);
    assert_eq!(ids(&result.install), ["O-A-1.0.0"]);
    assert_eq!(
        ids(&result.missing),
        ["Gone-Thing-1.0.0", "O-Vanished-2.0.0"]
    );
}
