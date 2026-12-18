//! Postgres type name → `.cstack` scalar name mapping.
//!
//! Deliberately a small whitelist, not a general SQL-type parser. Per
//! the design doc's explicit "unmapped → reported drift, never
//! guessed" rule (§5.2, §6 open question 3): only the exact Postgres
//! type each `.cstack` scalar's own emitter produces
//! (`crate::emit::postgres::columns::scalar_to_postgres`) round-trips
//! back to that scalar. Anything else — `varchar`/`bpchar` instead of
//! `text`, plain `timestamp` instead of `timestamptz`, `numeric`,
//! `jsonb`, arrays, domains, extension types — is reported as unmapped by
//! the caller rather than guessed at, because guessing risks
//! under-reporting real drift (design doc §9).
//!
//! `int2` and `int4` map to `SmallInt` and `Integer`, the scalars of
//! `Int @db.SmallInt` and `Int @db.Integer` (cratestack#1448), not to
//! `Int`: a live `int4` column is a different type from `Int`'s `int8`,
//! and the comparison must say so (an `Int` field over an `int4` column is
//! reported as drift). `int2` is also what an ordinal enum is stored as;
//! `crate::diff` treats the two as one stored type.
//!
//! `int8` maps to `Int`, never to `BigInt`, while `Int` is still the
//! 64-bit scalar (ADR 0019, PR B). Both scalars emit `BIGINT`, so
//! `int8` is the exact spelling of either and a one-name whitelist can
//! only hold one of them; `Int` is the one every existing schema uses,
//! and answering `BigInt` here would report all of them as drifted.
//! Introspection therefore never produces `BigInt` yet. PR C narrows
//! `Int` to `INTEGER` and flips this to `int4 -> Int`, `int8 -> BigInt`
//! (`docs/design/int-and-bigint.md` section 3.3); until then a schema
//! that declares `BigInt` compares as `Int` vs `BigInt` against a live
//! `int8` column, which is the accepted cost of shipping B and C in
//! one release.
pub(super) fn map_scalar(typname: &str, typtype: char, typcategory: char) -> Option<&'static str> {
    // `typtype != 'b'` excludes enums (`'e'`, handled separately via
    // `pg_enum` — see `super::enums`), domains (`'d'`), composite
    // types (`'c'`), and pseudo-types (`'p'`). `typcategory == 'A'`
    // excludes every array type regardless of element type — Postgres
    // represents `text[]` as its own base type (`_text`) with
    // `typtype = 'b'`, so the array check has to be separate from the
    // `typtype` one.
    if typtype != 'b' || typcategory == 'A' {
        return None;
    }
    match typname {
        "text" => Some("String"),
        "uuid" => Some("Uuid"),
        "timestamptz" => Some("DateTime"),
        "bool" => Some("Boolean"),
        "int8" => Some("Int"),
        // `Int @db.SmallInt` / `Int @db.Integer` (cratestack#1448).
        "int2" => Some("SmallInt"),
        "int4" => Some("Integer"),
        "float8" => Some("Float"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_common_scalar_set() {
        assert_eq!(map_scalar("text", 'b', 'S'), Some("String"));
        assert_eq!(map_scalar("uuid", 'b', 'U'), Some("Uuid"));
        assert_eq!(map_scalar("timestamptz", 'b', 'D'), Some("DateTime"));
        assert_eq!(map_scalar("bool", 'b', 'B'), Some("Boolean"));
        assert_eq!(map_scalar("int8", 'b', 'N'), Some("Int"));
        assert_eq!(map_scalar("float8", 'b', 'N'), Some("Float"));
    }

    #[test]
    fn narrower_int_widths_are_their_own_scalars_never_int() {
        // `Int` always emits `int8` (BIGINT) — see `scalar_to_postgres`
        // — so a live `int4`/`int2` column is genuinely different, not
        // an equivalent spelling of `Int`.
        assert_eq!(map_scalar("int4", 'b', 'N'), Some("Integer"));
        assert_eq!(map_scalar("int2", 'b', 'N'), Some("SmallInt"));
        assert_eq!(map_scalar("_int4", 'b', 'A'), None);
    }

    #[test]
    fn numeric_jsonb_bytea_are_unmapped() {
        assert_eq!(map_scalar("numeric", 'b', 'N'), None);
        assert_eq!(map_scalar("jsonb", 'b', 'U'), None);
        assert_eq!(map_scalar("bytea", 'b', 'U'), None);
    }

    #[test]
    fn arrays_are_unmapped_regardless_of_element_type() {
        assert_eq!(map_scalar("_text", 'b', 'A'), None);
        assert_eq!(map_scalar("_int8", 'b', 'A'), None);
    }

    #[test]
    fn domains_and_enums_are_unmapped_by_this_function() {
        // Enums get their own reconstruction path (`super::enums`);
        // this function only ever sees `typtype = 'b'` for a column
        // that's actually going to be treated as a mapped scalar.
        assert_eq!(map_scalar("text", 'd', 'S'), None);
        assert_eq!(map_scalar("order_status", 'e', 'E'), None);
    }
}
