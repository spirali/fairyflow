//! Linear undo and redo. Lasts for the session only.

use crate::model::Document;
use crate::op::OpError;
use crate::transaction::Transaction;

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
}

impl History {
    pub fn new() -> History {
        History::default()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Applies a new edit. Clears the redo stack.
    pub fn commit(
        &mut self,
        document: &mut Document,
        transaction: Transaction,
    ) -> Result<(), OpError> {
        let inverse = document.apply_transaction(transaction)?;
        self.undo.push(inverse);
        self.redo.clear();
        Ok(())
    }

    /// Reverses the latest edit and returns the transaction that was applied.
    pub fn undo(&mut self, document: &mut Document) -> Result<Option<Transaction>, OpError> {
        let Some(transaction) = self.undo.pop() else {
            return Ok(None);
        };
        let inverse = document.revert_transaction(transaction.clone())?;
        self.redo.push(inverse);
        Ok(Some(transaction))
    }

    /// Reapplies the latest undone edit and returns the transaction that was applied.
    pub fn redo(&mut self, document: &mut Document) -> Result<Option<Transaction>, OpError> {
        let Some(transaction) = self.redo.pop() else {
            return Ok(None);
        };
        let inverse = document.revert_transaction(transaction.clone())?;
        self.undo.push(inverse);
        Ok(Some(transaction))
    }
}
