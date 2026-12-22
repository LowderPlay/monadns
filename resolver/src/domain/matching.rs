/// A DNS name can match itself or a parent at a label boundary.
pub fn suffixes(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(name), |name| {
        name.split_once('.').map(|(_, parent)| parent)
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    Substring,
    Suffix,
    Exact,
}

impl MatchMode {
    pub fn rule(include_subdomains: bool) -> Self {
        if include_subdomains {
            Self::Suffix
        } else {
            Self::Exact
        }
    }

    pub fn matches(self, name: &str, pattern: &str) -> bool {
        match self {
            Self::Substring => !pattern.is_empty() && name.contains(pattern),
            Self::Suffix => {
                name == pattern
                    || name
                        .strip_suffix(pattern)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            }
            Self::Exact => name == pattern,
        }
    }
}

#[test]
fn suffixes_respect_label_boundaries() {
    assert_eq!(
        suffixes("a.example.org").collect::<Vec<_>>(),
        ["a.example.org", "example.org", "org"]
    );
    assert!(MatchMode::Suffix.matches("a.example.org", "example.org"));
    assert!(!MatchMode::Suffix.matches("notexample.org", "example.org"));
    assert!(!MatchMode::Exact.matches("a.example.org", "example.org"));
    assert!(MatchMode::Substring.matches("a.example.org", "exam"));
}
