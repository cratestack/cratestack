//! The targetless and expression-index [`ConflictTarget`] shapes
//! (cratestack#1443), `validate`, and the one `ON CONFLICT` renderer
//! the Postgres and SQLite backends share.

use cratestack_core::CratestackError;

use super::ConflictTarget;

impl ConflictTarget {
    /// Targetless `ON CONFLICT DO NOTHING`: a conflict on ANY unique
    /// index is skipped. For a table with several unique indexes, and
    /// for a role that cannot read the row back (so
    /// `.without_read_back()` is required).
    pub const fn any() -> Self {
        Self::Any
    }

    /// Target an expression index, e.g.
    /// `ConflictTarget::expression(&["member", "sha256(signed_bytes)"])`.
    pub const fn expression(exprs: &'static [&'static str]) -> Self {
        Self::Expression(exprs)
    }

    /// `true` for the targetless shape.
    pub const fn is_any(&self) -> bool {
        matches!(self, Self::Any | Self::AnyWithPredicate(_))
    }

    /// The expression list, for the expression-index shape.
    pub const fn as_expressions(&self) -> Option<&'static [&'static str]> {
        match self {
            Self::Expression(exprs) | Self::ExpressionWithPredicate(exprs, _) => Some(*exprs),
            _ => None,
        }
    }

    /// `true` when the existing row can be read back by the target's
    /// columns. Targetless and expression targets name no plain column
    /// to look it up by, so they cannot.
    pub const fn supports_read_back(&self) -> bool {
        !self.is_any() && self.as_expressions().is_none()
    }

    /// Reject a target that can never correspond to a real index. Every
    /// runtime entry point that consumes a `ConflictTarget` calls this
    /// before doing any SQL work.
    pub fn validate(&self) -> Result<(), CratestackError> {
        if self.is_primary_key() && self.predicate().is_some() {
            return Err(CratestackError::Validation(
                "ConflictTarget predicate requires ConflictTarget::columns(...); the primary \
                 key index is never partial, so a predicate on ConflictTarget::PRIMARY_KEY \
                 cannot correspond to any real index"
                    .to_owned(),
            ));
        }
        if matches!(self, Self::AnyWithPredicate(_)) {
            return Err(CratestackError::Validation(
                "ConflictTarget::any() names no index, so it cannot carry a where_index(..) \
                 predicate; use ConflictTarget::columns(..) or ::expression(..)"
                    .to_owned(),
            ));
        }
        if self.as_expressions().is_some_and(<[_]>::is_empty) {
            return Err(CratestackError::Validation(
                "ConflictTarget::expression(..) needs at least one expression".to_owned(),
            ));
        }
        Ok(())
    }

    /// [`Self::validate`] plus the upsert-only rule: `.upsert(..)`
    /// probes and updates by plain columns, so it cannot use the
    /// targetless or expression shapes.
    pub fn validate_for_upsert(&self) -> Result<(), CratestackError> {
        self.validate()?;
        if self.is_any() || self.as_expressions().is_some() {
            return Err(CratestackError::Validation(
                "targetless and expression-index conflict targets are supported by \
                 insert_if_absent only; upsert needs ConflictTarget::PRIMARY_KEY or \
                 ConflictTarget::columns(..)"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// Read-back needs plain columns; fail early, before any write,
    /// with the way out named.
    pub fn validate_read_back(&self, read_back: bool) -> Result<(), CratestackError> {
        if read_back && !self.supports_read_back() {
            return Err(CratestackError::Validation(
                "a targetless or expression-index conflict target cannot read the existing \
                 row back; call `.without_read_back()`"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// Render ` ON CONFLICT [(<target>) [WHERE <predicate>]]` (leading
    /// space included) for `INSERT ... DO NOTHING`. `primary_key` is the
    /// model's key column, used for the PK target.
    pub fn render_on_conflict(&self, primary_key: &str) -> String {
        let mut sql = String::from(" ON CONFLICT");
        if !self.is_any() {
            sql.push_str(" (");
            if let Some(exprs) = self.as_expressions() {
                for (idx, expr) in exprs.iter().enumerate() {
                    if idx > 0 {
                        sql.push_str(", ");
                    }
                    if is_plain_identifier(expr) {
                        sql.push_str(expr);
                    } else {
                        sql.push('(');
                        sql.push_str(expr);
                        sql.push(')');
                    }
                }
            } else {
                match self.as_columns() {
                    None => sql.push_str(primary_key),
                    Some(cols) => sql.push_str(&cols.join(", ")),
                }
            }
            sql.push(')');
        }
        if let Some(predicate) = self.predicate() {
            sql.push_str(" WHERE ");
            sql.push_str(predicate);
        }
        sql
    }
}

fn is_plain_identifier(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_each_shape() {
        let render = |t: ConflictTarget| t.render_on_conflict("id");
        assert_eq!(render(ConflictTarget::PrimaryKey), " ON CONFLICT (id)");
        assert_eq!(
            render(ConflictTarget::columns(&["a", "b"])),
            " ON CONFLICT (a, b)"
        );
        assert_eq!(render(ConflictTarget::any()), " ON CONFLICT");
        assert_eq!(
            render(ConflictTarget::expression(&[
                "member",
                "sha256(signed_bytes)"
            ])),
            " ON CONFLICT (member, (sha256(signed_bytes)))"
        );
        assert_eq!(
            render(ConflictTarget::expression(&["lower(k)"]).where_index("k IS NOT NULL")),
            " ON CONFLICT ((lower(k))) WHERE k IS NOT NULL"
        );
    }

    #[test]
    fn rejects_invalid_shapes() {
        assert!(ConflictTarget::any().where_index("x").validate().is_err());
        assert!(ConflictTarget::expression(&[]).validate().is_err());
        assert!(ConflictTarget::any().validate().is_ok());
        assert!(ConflictTarget::any().validate_for_upsert().is_err());
        assert!(
            ConflictTarget::expression(&["f(a)"])
                .validate_for_upsert()
                .is_err()
        );
        assert!(
            ConflictTarget::columns(&["a"])
                .validate_for_upsert()
                .is_ok()
        );
        assert!(ConflictTarget::any().validate_read_back(true).is_err());
        assert!(ConflictTarget::any().validate_read_back(false).is_ok());
    }
}
