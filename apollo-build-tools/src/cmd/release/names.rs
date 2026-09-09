use rand::seq::IndexedRandom;

const ADJECTIVES: &[&str] = &[
    "amber", "ancient", "arctic", "azure", "bold", "brave", "bright", "calm", "cedar", "cherry",
    "clever", "cloudy", "cobalt", "coral", "cosmic", "crisp", "crystal", "dawn", "deft", "denim",
    "dusty", "eager", "early", "ember", "fern", "fierce", "fleet", "flint", "frosty", "gentle",
    "gilded", "golden", "grand", "green", "hardy", "hollow", "indigo", "ivory", "jade", "jolly",
    "keen", "lively", "lunar", "maple", "misty", "mossy", "noble", "northern", "ocean", "olive",
    "onyx", "open", "opal", "pale", "patient", "peach", "pine", "plain", "plum", "polar", "proud",
    "quick", "quiet", "rapid", "rocky", "rose", "royal", "ruby", "rustic", "sage", "sandy",
    "sapphire", "scarlet", "serene", "silver", "sleek", "snowy", "solar", "steady", "stern",
    "still", "stone", "stormy", "sunny", "swift", "tawny", "teal", "tender", "timber", "tiny",
    "topaz", "tough", "trim", "vast", "velvet", "verdant", "vibrant", "violet", "vivid", "warm",
    "wild", "winter", "wispy", "witty",
];

const NOUNS: &[&str] = &[
    "anchor", "anvil", "apple", "arch", "arrow", "atlas", "basin", "beacon", "birch", "bison",
    "blade", "boulder", "bridge", "brook", "canyon", "cedar", "cello", "clover", "comet",
    "compass", "condor", "copper", "coral", "crane", "creek", "crow", "current", "delta", "dune",
    "eagle", "elm", "ember", "falcon", "farmer", "fern", "ferry", "field", "finch", "fjord",
    "flame", "flint", "forge", "fox", "gale", "garden", "gate", "glade", "glen", "glider", "grove",
    "harbor", "hare", "hawk", "heron", "hill", "hollow", "horizon", "inlet", "island", "juniper",
    "kettle", "lark", "ledge", "linden", "lynx", "maple", "marsh", "meadow", "mesa", "mill",
    "mist", "moon", "moose", "moss", "mountain", "oak", "otter", "owl", "pasture", "peak",
    "pebble", "petal", "pine", "plain", "plover", "pond", "prairie", "quill", "raven", "reed",
    "ridge", "river", "robin", "rock", "rushes", "sage", "salmon", "sandbar", "sapling", "shore",
    "sparrow", "spring", "spruce", "starling", "stone", "stream", "summit", "swallow", "swift",
    "thorn", "timber", "torrent", "trail", "trout", "vale", "valley", "vole", "warden", "warbler",
    "willow", "wolf", "wren",
];

/// Generate a random release branch name in the form `release/{adjective}-{noun}`.
pub(crate) fn generate() -> String {
    let mut rng = rand::rng();
    let adj = ADJECTIVES.choose(&mut rng).expect("word list is non-empty");
    let noun = NOUNS.choose(&mut rng).expect("word list is non-empty");
    format!("release/{adj}-{noun}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_format() {
        let name = generate();
        assert!(
            name.starts_with("release/"),
            "should start with release/: {name}"
        );
        let slug = name.strip_prefix("release/").unwrap();
        let parts: Vec<_> = slug.split('-').collect();
        assert!(parts.len() >= 2, "should have at least two parts: {name}");
    }

    #[test]
    fn test_generate_produces_varied_names() {
        let names: std::collections::HashSet<String> = (0..20).map(|_| generate()).collect();
        assert!(
            names.len() > 1,
            "should produce varied names, got: {names:?}"
        );
    }
}
