use super::*;
use clin_core::{
    operation::{ErrorCode, error_code},
    storage::document_recovery::{Decision, DraftReview},
};

pub(super) struct Review {
    pub index: usize,
    pub record: Arc<DraftReview>,
    pub confirm: bool,
    pub disk: bool,
}

impl Browser {
    pub(super) fn review(&mut self, index: usize, cx: &mut Context<Self>) {
        let s = &mut self.session;
        if s.resolving || s.edit.is_some() {
            return;
        }
        let Some(vault) = s.vault.clone() else { return };
        s.disclosure = None;
        s.loading_hit = false;
        s.entry.cancel();
        s.review = None;
        let ticket = s.entry.start();
        let task = cx
            .background_executor()
            .spawn(async move { vault.storage.review_draft(index) });
        s.entry.task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |b, cx| {
                let s = &mut b.session;
                s.entry.task = None;
                s.notice = match result {
                    Ok(None) => Some("No recovery records found."),
                    Ok(Some(record)) => {
                        s.review = Some(Review {
                            index,
                            record: Arc::new(record),
                            confirm: false,
                            disk: false,
                        });
                        s.workspace.sync_recovery(true);
                        s.focus = Some(b.focus.recovery.clone());
                        None
                    }
                    Err(err) if error_code(&err) == ErrorCode::Busy => {
                        Some("Recovery busy. Retry when other editors have closed.")
                    }
                    Err(_) => Some("Cannot inspect recovery. Check permissions, then retry."),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn resolve(&mut self, decision: Decision, cx: &mut Context<Self>) {
        let s = &mut self.session;
        if s.resolving {
            return;
        }
        let Some(review) = &mut s.review else { return };
        if decision == Decision::Discard && !review.confirm {
            review.confirm = true;
            cx.notify();
            return;
        }
        let vault = s.vault.clone().unwrap();
        let record = review.record.clone();
        s.resolving = true;
        let task = cx.background_executor().spawn(async move {
            vault.storage.resolve_draft(&record, decision).map(|()| {
                decision != Decision::Apply
                    || vault.record_goals(
                        record.id(),
                        Some(record.disk().unwrap_or_default()),
                        record.local(),
                    )
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |b, cx| {
                let s = &mut b.session;
                s.resolving = false;
                s.review = None;
                s.workspace.sync_recovery(s.disk.is_some());
                s.notice = Some(match result {
                    Ok(true) => "Selected recovery record resolved.",
                    Ok(false) => "Draft applied; could not update writing goals.",
                    Err(e) if error_code(&e) == ErrorCode::Busy => {
                        "Recovery busy. Retry after other editors close."
                    }
                    Err(_) => "Recovery not confirmed. Review disk and remaining records again.",
                });
                b.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
