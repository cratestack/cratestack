use super::*;
use crate::{ConfigEntry, SourceSpan};

const SPAN: SourceSpan = SourceSpan {
    start: 0,
    end: 0,
    line: 1,
};

fn datasource(value: Option<&str>) -> Datasource {
    Datasource {
        docs: Vec::new(),
        name: "db".into(),
        name_span: SPAN,
        entries: value
            .map(|value| ConfigEntry {
                key: KEY.into(),
                value: value.into(),
            })
            .into_iter()
            .collect(),
        span: SPAN,
    }
}

#[test]
fn unset_is_none() {
    assert_eq!(postgres_min_version(None), Ok(None));
    assert_eq!(postgres_min_version(Some(&datasource(None))), Ok(None));
}

#[test]
fn an_integer_of_at_least_sixteen_is_accepted() {
    for (text, version) in [("16", 16), (" 18 ", 18), ("19", 19)] {
        assert_eq!(
            postgres_min_version(Some(&datasource(Some(text)))),
            Ok(Some(version))
        );
    }
}

#[test]
fn old_or_malformed_values_are_refused() {
    for text in ["15", "0", "\"18\"", "18.0", "abc", "-1", ""] {
        assert!(
            postgres_min_version(Some(&datasource(Some(text)))).is_err(),
            "{text}"
        );
    }
}
