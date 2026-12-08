use bevy::prelude::*;

use openzt2_zoo_state::construction::construction_edit_history_types::ConstructionEditDirection;
use openzt2_zoo_state::construction::construction_edit_history_types::ConstructionEditHistory;
use openzt2_zoo_state::construction::construction_transaction_types::EditTransaction;
use openzt2_zoo_state::construction::construction_transaction_types::TransactionState;

pub(crate) fn append_applied_transaction_and_discard_redo_branch(
    commands: &mut Commands,
    construction_edit_history: &mut ConstructionEditHistory,
    applied_transaction: Entity,
) {
    // A replayed initial-commit record must not append the same entity
    // twice or discard the redo branch of an already recorded edit.
    if construction_edit_history.entries.contains(&applied_transaction) {
        return;
    }
    construction_edit_history.cursor = construction_edit_history.cursor.min(construction_edit_history.entries.len());
    for discarded_redo_transaction in construction_edit_history
        .entries
        .drain(construction_edit_history.cursor..)
    {
        if discarded_redo_transaction != applied_transaction {
            commands.entity(discarded_redo_transaction).despawn();
        }
    }

    if construction_edit_history.limit == 0 {
        commands.entity(applied_transaction).despawn();
        construction_edit_history.cursor = 0;
        return;
    }

    construction_edit_history.entries.push(applied_transaction);
    construction_edit_history.cursor = construction_edit_history.entries.len();
    if construction_edit_history.entries.len() > construction_edit_history.limit {
        let oldest_retained_transaction = construction_edit_history.entries.remove(0);
        commands.entity(oldest_retained_transaction).despawn();
        construction_edit_history.cursor -= 1;
    }
}

pub(crate) fn requested_undo_or_redo_transaction(
    construction_edit_history: &ConstructionEditHistory,
    direction: ConstructionEditDirection,
) -> Option<Entity> {
    match direction {
        ConstructionEditDirection::Undo => construction_edit_history
            .cursor
            .checked_sub(1)
            .and_then(|index| construction_edit_history.entries.get(index).copied()),
        ConstructionEditDirection::Redo => construction_edit_history
            .entries
            .get(construction_edit_history.cursor)
            .copied(),
    }
}

pub(crate) fn accept_undo_or_redo_and_advance_history_cursor(
    construction_edit_history: &mut ConstructionEditHistory,
    transaction: Entity,
    direction: ConstructionEditDirection,
    edit_transaction: &mut EditTransaction,
) -> bool {
    match direction {
        ConstructionEditDirection::Undo
            if construction_edit_history.cursor.checked_sub(1)
                .and_then(|index| construction_edit_history.entries.get(index))
                    == Some(&transaction)
                && edit_transaction.state == TransactionState::Applied =>
        {
            construction_edit_history.cursor -= 1;
            edit_transaction.state = TransactionState::Undone;
            true
        }
        ConstructionEditDirection::Redo
            if construction_edit_history
                .entries
                .get(construction_edit_history.cursor)
                == Some(&transaction)
                && edit_transaction.state == TransactionState::Undone =>
        {
            construction_edit_history.cursor += 1;
            edit_transaction.state = TransactionState::Applied;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod classic_construction_history_tests {
    use super::*;
    use openzt2_zoo_state::economy::money_types::Money;
    use openzt2_zoo_state::construction::construction_edit_history_types::RecordAppliedConstructionTransaction;
    use crate::construction::construction_edit_history_settlement::record_applied_construction_transactions_in_history;

    #[test]
    fn duplicate_initial_record_preserves_redo_branch_and_history_identity() {
        let mut app = App::new();
        app.insert_resource(ConstructionEditHistory::with_limit(8))
            .add_message::<RecordAppliedConstructionTransaction>()
            .add_systems(Update, record_applied_construction_transactions_in_history);
        let first = app.world_mut().spawn(EditTransaction {
            sequence: 1, state: TransactionState::Applied, cost: Money(100),
        }).id();
        let second = app.world_mut().spawn(EditTransaction {
            sequence: 2, state: TransactionState::Undone, cost: Money(100),
        }).id();
        {
            let mut history = app.world_mut().resource_mut::<ConstructionEditHistory>();
            history.entries = vec![first, second];
            history.cursor = 1;
        }
        for _ in 0..2 {
            app.world_mut().write_message(RecordAppliedConstructionTransaction(first));
        }
        app.update();
        let history = app.world().resource::<ConstructionEditHistory>();
        assert_eq!(history.entries, vec![first, second]);
        assert_eq!(history.cursor, 1);
        assert!(app.world().get_entity(second).is_ok());
    }

    #[test]
    fn invalid_history_cursor_cannot_panic_or_accept_undo() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let mut history = ConstructionEditHistory::with_limit(8);
        history.entries.push(entity);
        history.cursor = 4;
        let mut transaction = EditTransaction {
            sequence: 1, state: TransactionState::Applied, cost: Money(100),
        };
        assert_eq!(requested_undo_or_redo_transaction(&history, ConstructionEditDirection::Undo), None);
        assert!(!accept_undo_or_redo_and_advance_history_cursor(
            &mut history, entity, ConstructionEditDirection::Undo, &mut transaction));
        assert_eq!(transaction.state, TransactionState::Applied);
    }
}
