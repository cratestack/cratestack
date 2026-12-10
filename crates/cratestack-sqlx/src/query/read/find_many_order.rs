//! [`FindMany::effective_order_by`]: the ordering `find_many` and its SQL
//! previews actually use.

use crate::OrderClause;

use super::find_many::FindMany;

impl<M: 'static, PK: 'static> FindMany<'_, M, PK> {
    /// The caller's ordering, plus the primary key as a tiebreaker when a
    /// relation-scalar sort is present and the key is not already ordered on.
    pub(super) fn effective_order_by(&self) -> Vec<OrderClause> {
        let mut order_by = self.order_by.clone();
        let Some(direction) = order_by
            .iter()
            .find(|clause| clause.is_relation_scalar())
            .map(OrderClause::direction)
        else {
            return order_by;
        };

        if order_by
            .iter()
            .any(|clause| clause.targets_column(self.descriptor.primary_key()))
        {
            return order_by;
        }

        order_by.push(OrderClause::column(
            self.descriptor.primary_key(),
            direction,
        ));
        order_by
    }
}
