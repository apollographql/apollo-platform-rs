mod differential;

use super::*;

#[test]
fn exponential_alias_expansion_is_refused_without_building_it() {
    // Nine levels of ten aliases would expand to a billion nodes.
    let mut source = String::from("l0: &l0 [lol]\n");
    for level in 1..=9 {
        let aliases = vec![format!("*l{}", level - 1); 10].join(", ");
        source.push_str(&format!("l{level}: &l{level} [{aliases}]\n"));
    }
    let Err(ReadError::Yaml(error)) = read(&source) else {
        panic!("the expansion is refused");
    };
    assert_eq!(error.to_string(), "repetition limit exceeded");
}
