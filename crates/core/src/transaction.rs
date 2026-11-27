//! A transaction is an ordered list of ops applied as one undo step.

use crate::ids::SceneId;
use crate::model::Document;
use crate::op::{Op, OpError};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transaction {
    pub ops: Vec<Op>,
}

impl Transaction {
    pub fn new(ops: Vec<Op>) -> Transaction {
        Transaction { ops }
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// The scenes this transaction names, first appearance first.
    pub fn scenes(&self) -> Vec<SceneId> {
        let mut scenes: Vec<SceneId> = Vec::new();
        for op in &self.ops {
            if let Some(id) = op.scene()
                && !scenes.contains(id)
            {
                scenes.push(id.clone());
            }
        }
        scenes
    }
}

impl Document {
    /// Applies every op in order and returns the inverse transaction. If an op
    /// fails, those already applied are reversed and the document is unchanged.
    pub fn apply_transaction(&mut self, transaction: Transaction) -> Result<Transaction, OpError> {
        self.run(transaction, Document::apply)
    }

    /// [`Document::apply_transaction`] for a transaction that undoes or redoes an applied one.
    pub(crate) fn revert_transaction(
        &mut self,
        transaction: Transaction,
    ) -> Result<Transaction, OpError> {
        self.run(transaction, Document::revert)
    }

    fn run(
        &mut self,
        transaction: Transaction,
        apply: fn(&mut Document, Op) -> Result<Op, OpError>,
    ) -> Result<Transaction, OpError> {
        let mut inverses = Vec::with_capacity(transaction.ops.len());
        for op in transaction.ops {
            match apply(self, op) {
                Ok(inverse) => inverses.push(inverse),
                Err(error) => {
                    for inverse in inverses.into_iter().rev() {
                        self.revert(inverse)
                            .expect("an inverse of an applied op always applies");
                    }
                    return Err(error);
                }
            }
        }
        inverses.reverse();
        Ok(Transaction::new(inverses))
    }
}
