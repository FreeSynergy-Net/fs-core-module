//! Rows of the core maker: the checked set and its making order.

#![cfg(unix)]

use fs_core_organizer::{Maker, MakerError, Makers};
use fs_core_value::{CheckedName, ModuleName};

struct Fake(ModuleName, Vec<ModuleName>);

fn name(text: &str) -> ModuleName {
    ModuleName::parse(text).expect("a test name is a kebab word")
}

fn fake(key: &str, needs: &[&str]) -> Fake {
    Fake(name(key), needs.iter().map(|n| name(n)).collect())
}

impl Maker for Fake {
    fn key(&self) -> &ModuleName {
        &self.0
    }
    fn needs(&self) -> &[ModuleName] {
        &self.1
    }
}

fn keys(makers: &Makers<Fake>) -> Vec<&str> {
    makers.in_order().iter().map(|m| m.key().as_str()).collect()
}

#[test]
fn maker_needs_come_before_the_module() {
    let set = Makers::order(vec![
        fake("packages", &["person", "catalog"]),
        fake("catalog", &["person"]),
        fake("person", &[]),
    ])
    .unwrap();
    assert_eq!(keys(&set), ["person", "catalog", "packages"]);
}

#[test]
fn maker_independent_modules_keep_the_given_order() {
    let set = Makers::order(vec![
        fake("zeta", &[]),
        fake("alpha", &[]),
        fake("mid", &[]),
    ])
    .unwrap();
    assert_eq!(keys(&set), ["zeta", "alpha", "mid"]);
}

#[test]
fn maker_duplicate_key_is_refused() {
    let err = Makers::order(vec![fake("person", &[]), fake("person", &[])])
        .err()
        .unwrap();
    assert_eq!(err, MakerError::Duplicate(name("person")));
}

#[test]
fn maker_unknown_need_is_refused_naming_both() {
    let err = Makers::order(vec![fake("packages", &["catalog"])])
        .err()
        .unwrap();
    assert_eq!(
        err,
        MakerError::Unknown {
            module: name("packages"),
            needs: name("catalog")
        }
    );
}

#[test]
fn maker_cycle_is_refused() {
    let err = Makers::order(vec![fake("one", &["two"]), fake("two", &["one"])])
        .err()
        .unwrap();
    assert!(matches!(err, MakerError::Cycle(_)));
}

#[test]
fn maker_a_module_needing_itself_is_a_cycle() {
    let err = Makers::order(vec![fake("one", &["one"])]).err().unwrap();
    assert_eq!(err, MakerError::Cycle(name("one")));
}

#[test]
fn maker_empty_set_is_fine() {
    assert!(
        Makers::<Fake>::order(Vec::new())
            .unwrap()
            .in_order()
            .is_empty()
    );
}

#[test]
fn maker_cycle_names_a_module_on_the_cycle_not_one_that_only_needs_it() {
    let err = Makers::order(vec![
        fake("a", &["b"]),
        fake("b", &["c"]),
        fake("c", &["b"]),
    ])
    .err()
    .unwrap();
    let MakerError::Cycle(name) = err else {
        panic!("a cycle was expected");
    };
    assert!(
        name.as_str() == "b" || name.as_str() == "c",
        "named {}",
        name.as_str()
    );
}
