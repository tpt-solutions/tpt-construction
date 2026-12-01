// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Vendor (supplier) status.
//!
//! A vendor starts `Pending`, is `Approved` once its checks are complete, and can
//! be placed `OnHold` (reversible) or `Blocked` (needs fresh approval). Only an
//! approved vendor can receive a purchase order.

use serde::{Deserialize, Serialize};
use tpt_c_core::VendorId;

use crate::ProcurementError;

/// Where a vendor stands in the approval process.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VendorStatus {
    /// Waiting for checks to complete.
    Pending,
    /// Approved to receive orders.
    Approved,
    /// Temporarily unavailable, with the reason. Reversible with [`Vendor::reinstate`].
    OnHold {
        /// Why the vendor is on hold.
        reason: String,
    },
    /// Not to be used. Returning to service needs [`Vendor::submit_for_approval`]
    /// and a new approval.
    Blocked {
        /// Why the vendor is blocked.
        reason: String,
    },
}

/// A supplier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vendor {
    /// Vendor identifier.
    pub id: VendorId,
    /// Trading name.
    pub name: String,
    /// Categories of goods or services supplied, for example `Concrete`.
    pub categories: Vec<String>,
    /// Current status.
    pub status: VendorStatus,
}

impl Vendor {
    /// A new vendor, pending approval.
    pub fn new(id: VendorId, name: impl Into<String>, categories: Vec<String>) -> Self {
        Vendor {
            id,
            name: name.into(),
            categories,
            status: VendorStatus::Pending,
        }
    }

    /// Whether orders may be placed with this vendor.
    pub fn can_receive_orders(&self) -> bool {
        self.status == VendorStatus::Approved
    }

    /// Approve a pending vendor.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::InvalidTransition`] unless the vendor is pending.
    pub fn approve(&mut self) -> Result<(), ProcurementError> {
        match self.status {
            VendorStatus::Pending => {
                self.status = VendorStatus::Approved;
                Ok(())
            }
            _ => Err(self.invalid("approve")),
        }
    }

    /// Put an approved vendor on hold.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::InvalidTransition`] unless the vendor is approved.
    pub fn hold(&mut self, reason: impl Into<String>) -> Result<(), ProcurementError> {
        match self.status {
            VendorStatus::Approved => {
                self.status = VendorStatus::OnHold {
                    reason: reason.into(),
                };
                Ok(())
            }
            _ => Err(self.invalid("hold")),
        }
    }

    /// Return an on-hold vendor to approved.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::InvalidTransition`] unless the vendor is on hold.
    pub fn reinstate(&mut self) -> Result<(), ProcurementError> {
        match self.status {
            VendorStatus::OnHold { .. } => {
                self.status = VendorStatus::Approved;
                Ok(())
            }
            _ => Err(self.invalid("reinstate")),
        }
    }

    /// Block a vendor from any further orders. Allowed from any state.
    pub fn block(&mut self, reason: impl Into<String>) {
        self.status = VendorStatus::Blocked {
            reason: reason.into(),
        };
    }

    /// Send a blocked vendor back to pending, for a fresh approval.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::InvalidTransition`] unless the vendor is blocked.
    pub fn submit_for_approval(&mut self) -> Result<(), ProcurementError> {
        match self.status {
            VendorStatus::Blocked { .. } => {
                self.status = VendorStatus::Pending;
                Ok(())
            }
            _ => Err(self.invalid("resubmit")),
        }
    }

    fn invalid(&self, action: &'static str) -> ProcurementError {
        ProcurementError::InvalidTransition {
            action,
            status: match self.status {
                VendorStatus::Pending => "pending",
                VendorStatus::Approved => "approved",
                VendorStatus::OnHold { .. } => "on-hold",
                VendorStatus::Blocked { .. } => "blocked",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn vendor() -> Vendor {
        Vendor::new(
            VendorId::from_uuid(Uuid::from_u128(3)),
            "Ready Mix Co",
            vec!["Concrete".into()],
        )
    }

    #[test]
    fn only_approved_vendors_receive_orders() {
        let mut v = vendor();
        assert!(!v.can_receive_orders());
        v.approve().unwrap();
        assert!(v.can_receive_orders());
        v.hold("insurance lapsed").unwrap();
        assert!(!v.can_receive_orders());
        v.reinstate().unwrap();
        assert!(v.can_receive_orders());
    }

    #[test]
    fn blocking_needs_fresh_approval_and_invalid_moves_are_errors() {
        let mut v = vendor();
        assert!(v.hold("x").is_err(), "cannot hold a pending vendor");
        v.approve().unwrap();
        v.block("fraud concern");
        assert!(!v.can_receive_orders());
        assert!(v.approve().is_err());
        v.submit_for_approval().unwrap();
        assert_eq!(v.status, VendorStatus::Pending);
    }
}
