//! Saved logins and pages: when to offer to keep a password, and how one gets into a form.
//!
//! A password is offered for saving once the form it was typed into is gone, so not after a
//! sign-in that failed. The site always comes from the engine's record of the document, never from
//! the page, and our own UI only ever gets the names.

use super::{Shell, autofill_allowed, on_shell, setting_on, to_ui};
use crate::bridge::{self, ToUi};
use engine_api::{LoginEvent, LoginPage, ViewId};
use engine_cef::CefEngine;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// The form or the page has to go within this time, or the sign-in counts as failed.
const PATIENCE: Duration = Duration::from_secs(60);
/// A form that is back this soon after the offer: the sign-in failed.
const REGRET: Duration = Duration::from_secs(20);
/// The page after the sign-in has this long to turn out to be the form again.
const SETTLE_MS: i64 = 1200;
/// A name given on one page belongs to the password on the next.
const STEP: Duration = Duration::from_secs(180);

/// A password that was typed and sent; nobody knows yet whether it was right.
#[derive(Debug)]
struct Sent {
    number: u64,
    host: String,
    username: String,
    password: String,
    /// A new account or a changed password: a form to sign in with may well follow it.
    new: bool,
    at: Instant,
    over: bool,
}

/// "Save password?", waiting for an answer. The password stays here, in Rust.
#[derive(Debug)]
struct Offer {
    view: ViewId,
    host: String,
    username: String,
    password: String,
    /// Set when the site and username are saved already with a different password.
    update_id: Option<String>,
    new: bool,
    at: Instant,
}

/// "Which login?", waiting for an answer.
#[derive(Debug)]
struct Choice {
    view: ViewId,
    page: LoginPage,
    password: bool,
    names: Vec<vault::SavedName>,
}

/// The first of two pages was filled in; the second gets the password that goes with it.
#[derive(Debug)]
struct Step {
    host: String,
    id: String,
    at: Instant,
}

#[derive(Debug, Default)]
pub struct Logins {
    sent: HashMap<ViewId, Sent>,
    offers: HashMap<u64, Offer>,
    choices: HashMap<u64, Choice>,
    /// Names typed on the first of two pages: site, name, when.
    names: HashMap<ViewId, (String, String, Instant)>,
    steps: HashMap<ViewId, Step>,
    /// "Not now" was the answer: not asked again by itself for this site in this tab.
    refused: HashSet<(ViewId, String)>,
    /// Lookups the secure store is still working on: a second click while you type the keyring's
    /// password doesn't ask twice.
    asking: HashSet<ViewId>,
}

impl Logins {
    /// The password on this page answers one that was sent before: that sign-in failed. Returns
    /// the offers to take back.
    fn form_again(&mut self, view: ViewId, host: &str) -> Vec<u64> {
        if let Some(s) = self.sent.get(&view)
            && s.over
            && !s.new
            && s.host == host
        {
            self.sent.remove(&view);
        }
        let wrong =
            |o: &Offer| o.view == view && !o.new && o.host == host && o.at.elapsed() < REGRET;
        let gone: Vec<u64> = self
            .offers
            .iter()
            .filter(|(_, o)| wrong(o))
            .map(|(r, _)| *r)
            .collect();
        for r in &gone {
            self.offers.remove(r);
        }
        gone
    }

    /// The name for a password that came without one.
    fn name_before(&self, view: ViewId, host: &str) -> String {
        match self.names.get(&view) {
            Some((h, name, at)) if vault::same_family(h, host) && at.elapsed() < STEP => {
                name.clone()
            }
            _ => String::new(),
        }
    }

    fn forget(&mut self, view: ViewId) {
        self.sent.remove(&view);
        self.names.remove(&view);
        self.steps.remove(&view);
        self.refused.retain(|(v, _)| *v != view);
        self.asking.remove(&view);
    }
}

/// Those that go with a name that was typed already, here or on the page before.
fn named(mut all: Vec<vault::SavedName>, typed: &str) -> Vec<vault::SavedName> {
    all.retain(|n| typed.is_empty() || n.username.eq_ignore_ascii_case(typed));
    all
}

fn gone(request: u64, kind: &'static str) {
    CefEngine.send_to_ui(&bridge::to_json(&ToUi::PromptGone { request, kind }));
}

impl Shell {
    pub(super) fn on_login(&mut self, view: ViewId, page: &LoginPage, what: &LoginEvent) {
        let host = vault::host_key(&page.url);
        match what {
            LoginEvent::Name { username } => {
                if !self.is_private && username.len() <= 512 {
                    let name = (host, username.clone(), Instant::now());
                    self.logins.names.insert(view, name);
                }
            }
            LoginEvent::Sent {
                username,
                password,
                new,
            } => {
                self.withdraw_choice(view);
                self.login_sent(view, host, username, password, *new);
            }
            LoginEvent::Gone => self.login_over(view),
            LoginEvent::Left => {
                if page.main {
                    self.withdraw_choice(view);
                }
                self.login_over(view);
            }
            LoginEvent::Form { password, new } => {
                if *password {
                    for request in self.logins.form_again(view, &host) {
                        gone(request, "save-login");
                    }
                }
                if !new {
                    self.on_login_form(view, page, *password, host);
                }
            }
            LoginEvent::Field { password, username } => {
                self.on_login_field(view, page, *password, username, host);
            }
        }
    }

    fn login_sent(&mut self, view: ViewId, host: String, name: &str, password: &str, new: bool) {
        if self.is_private
            || host.is_empty()
            || password.is_empty()
            || password.len() > 1024
            || name.len() > 512
            || !setting_on("offerSavePasswords")
        {
            return;
        }
        let username = if name.is_empty() {
            self.logins.name_before(view, &host)
        } else {
            name.to_string()
        };
        self.next_request += 1;
        self.logins.sent.insert(
            view,
            Sent {
                number: self.next_request,
                host,
                username,
                password: password.to_string(),
                new,
                at: Instant::now(),
                over: false,
            },
        );
    }

    /// The form a login was sent from is gone. If it doesn't come back at once, that was right.
    fn login_over(&mut self, view: ViewId) {
        let Some(sent) = self.logins.sent.get_mut(&view) else {
            return;
        };
        if sent.at.elapsed() > PATIENCE {
            self.logins.sent.remove(&view);
        } else if !sent.over {
            sent.over = true;
            let number = sent.number;
            CefEngine.after(SETTLE_MS, move || {
                on_shell(move |s| s.login_settled(view, number));
            });
        }
    }

    /// A tab closes. A window for signing in does that when it worked, so what was typed there is
    /// offered in the page that comes after it.
    pub(super) fn login_tab_closed(&mut self, view: ViewId) {
        let popup = self.tabs.iter().any(|t| t.view == view && t.popup);
        self.withdraw_choice(view);
        let sent = self.logins.sent.remove(&view);
        self.logins.forget(view);
        if let Some(sent) = sent.filter(|s| popup && !s.over && s.at.elapsed() < PATIENCE) {
            CefEngine.after(SETTLE_MS, move || {
                on_shell(move |s| {
                    if let Some(shown) = s.shown {
                        s.ask_to_save(shown, sent);
                    }
                });
            });
        }
    }

    fn login_settled(&mut self, view: ViewId, number: u64) {
        if self.logins.sent.get(&view).map(|s| s.number) == Some(number)
            && let Some(sent) = self.logins.sent.remove(&view)
        {
            self.ask_to_save(view, sent);
        }
    }

    fn ask_to_save(&mut self, view: ViewId, sent: Sent) {
        self.vault.run(move |v| {
            if v.is_never(&sent.host) {
                return;
            }
            let Some(change) = v.change_by(&sent.host, &sent.username, &sent.password) else {
                return;
            };
            let offer = Offer {
                view,
                host: sent.host,
                username: sent.username,
                password: sent.password,
                update_id: match change {
                    vault::Change::New => None,
                    vault::Change::Password(id) => Some(id),
                },
                new: sent.new,
                at: Instant::now(),
            };
            on_shell(move |s| s.offer_to_save(offer));
        });
    }

    fn offer_to_save(&mut self, login: Offer) {
        let view = login.view;
        self.logins.offers.retain(|_, p| p.view != view);
        self.next_request += 1;
        let request = self.next_request;
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::SaveLoginPrompt {
            view,
            request,
            host: login.host.clone(),
            username: login.username.clone(),
            update: login.update_id.is_some(),
        }));
        self.logins.offers.insert(request, login);
    }

    pub(super) fn answer_save_login(&mut self, request: u64, action: &str) {
        let Some(p) = self.logins.offers.remove(&request) else {
            return;
        };
        match action {
            "save" => self.change_vault(move |v| match &p.update_id {
                Some(id) => v.update(id, None, None, Some(p.password)),
                None => v.add(&p.host, &p.username, &p.password).map(|_| ()),
            }),
            "never" => self.change_vault(move |v| {
                v.add_never(&p.host);
                Ok(())
            }),
            _ => {}
        }
    }

    /// Whether a saved login may go into this document at all, and whether without asking: not
    /// into a frame of another site, which the page around it could have placed anywhere.
    fn may_fill(&self, view: ViewId, page: &LoginPage) -> Option<bool> {
        let top = self.tab_urls.get(&view)?;
        (setting_on("autofillPasswords") && autofill_allowed(top) && autofill_allowed(&page.url))
            .then(|| {
                let (top, own) = (vault::host_key(top), vault::host_key(&page.url));
                page.main || vault::same_family(&top, &own)
            })
    }

    /// A page shows a form to sign in with, and there may be a login for it.
    fn on_login_form(&mut self, view: ViewId, page: &LoginPage, password: bool, host: String) {
        if self.may_fill(view, page) != Some(true) {
            return;
        }
        if password
            && let Some(step) = self.logins.steps.remove(&view)
            && step.host == host
            && step.at.elapsed() < STEP
        {
            self.fill_login(view, page.clone(), step.id);
            return;
        }
        if self.logins.refused.contains(&(view, host.clone())) {
            return;
        }
        let page = page.clone();
        let before = self.logins.name_before(view, &host);
        self.vault.run(move |v| {
            let names = named(v.names_for(&host), &before);
            if !names.is_empty() {
                on_shell(move |s| s.offer_choice(view, page, password, names));
            }
        });
    }

    /// The person clicked an empty field of a form: fill the saved login, or ask which one.
    fn on_login_field(
        &mut self,
        view: ViewId,
        page: &LoginPage,
        password: bool,
        typed: &str,
        host: String,
    ) {
        let Some(at_once) = self.may_fill(view, page) else {
            return;
        };
        if !self.logins.asking.insert(view) {
            return;
        }
        let page = page.clone();
        let typed = match typed.trim() {
            "" => self.logins.name_before(view, &host),
            name => name.to_string(),
        };
        self.vault.run(move |v| {
            let names = named(v.names_for(&host), &typed);
            on_shell(move |s| {
                s.logins.asking.remove(&view);
                match names.as_slice() {
                    [] => {}
                    [only] if at_once && only.host.is_empty() => {
                        let only = only.clone();
                        s.withdraw_choice(view);
                        s.fill_with(view, page, password, only);
                    }
                    _ => s.offer_choice(view, page, password, names),
                }
            });
        });
    }

    fn offer_choice(
        &mut self,
        view: ViewId,
        page: LoginPage,
        password: bool,
        names: Vec<vault::SavedName>,
    ) {
        if !self.contains(view) {
            return;
        }
        self.logins.choices.retain(|_, c| c.view != view);
        self.next_request += 1;
        let request = self.next_request;
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::FillChoices {
            view,
            request,
            host: vault::host_key(&page.url),
            logins: names
                .iter()
                .map(|n| bridge::FillChoice {
                    id: n.id.clone(),
                    username: n.username.clone(),
                    host: n.host.clone(),
                })
                .collect(),
        }));
        let choice = Choice {
            view,
            page,
            password,
            names,
        };
        self.logins.choices.insert(request, choice);
    }

    fn withdraw_choice(&mut self, view: ViewId) {
        self.logins.choices.retain(|request, c| {
            if c.view == view {
                gone(*request, "fill-choice");
            }
            c.view != view
        });
    }

    pub(super) fn answer_fill(&mut self, request: u64, id: Option<&str>) {
        let Some(c) = self.logins.choices.remove(&request) else {
            return;
        };
        match c.names.into_iter().find(|n| Some(n.id.as_str()) == id) {
            Some(name) => self.fill_with(c.view, c.page, c.password, name),
            None => {
                let host = vault::host_key(&c.page.url);
                self.logins.refused.insert((c.view, host));
            }
        }
    }

    fn fill_with(&mut self, view: ViewId, page: LoginPage, password: bool, name: vault::SavedName) {
        if password {
            return self.fill_login(view, page, name.id);
        }
        if self.may_fill(view, &page).is_some() {
            CefEngine.fill_login(view, &page, &name.username, "");
            let step = Step {
                host: vault::host_key(&page.url),
                id: name.id,
                at: Instant::now(),
            };
            self.logins.steps.insert(view, step);
        }
    }

    /// The secure store can take as long as you take to type its password: the engine looks again
    /// whether the document is still there.
    fn fill_login(&mut self, view: ViewId, page: LoginPage, id: String) {
        self.vault.run(move |v| match v.get_credentials(&id) {
            Ok((username, password)) => on_shell(move |s| {
                if s.may_fill(view, &page).is_some() {
                    CefEngine.fill_login(view, &page, &username, &password);
                }
            }),
            Err(message) => to_ui(ToUi::VaultError { message }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(host: &str, new: bool, over: bool) -> Sent {
        Sent {
            number: 1,
            host: host.into(),
            username: "me".into(),
            password: "x".into(),
            new,
            at: Instant::now(),
            over,
        }
    }

    #[test]
    fn a_form_that_comes_back_means_the_sign_in_failed() {
        let mut l = Logins::default();
        l.sent.insert(1, sent("a.example", false, true));
        l.form_again(1, "a.example");
        assert!(l.sent.is_empty());
        // Another site's form, or the same page before anything happened, says nothing.
        l.sent.insert(1, sent("a.example", false, true));
        l.form_again(1, "b.example");
        l.form_again(2, "a.example");
        assert_eq!(l.sent.len(), 1);
        l.sent.insert(1, sent("a.example", false, false));
        l.form_again(1, "a.example");
        assert_eq!(l.sent.len(), 1);
        // "Your account is ready, now sign in": the new password is still worth keeping.
        l.sent.insert(1, sent("a.example", true, true));
        l.form_again(1, "a.example");
        assert_eq!(l.sent.len(), 1);
    }

    #[test]
    fn an_offer_is_taken_back_when_the_form_returns() {
        let mut l = Logins::default();
        let offer = |new| Offer {
            view: 1,
            host: "a.example".into(),
            username: "me".into(),
            password: "x".into(),
            update_id: None,
            new,
            at: Instant::now(),
        };
        l.offers.insert(7, offer(false));
        l.offers.insert(8, offer(true));
        assert_eq!(l.form_again(1, "a.example"), [7]);
        assert_eq!(l.offers.len(), 1);
    }

    #[test]
    fn the_name_of_the_page_before() {
        let mut l = Logins::default();
        let name = ("login.example.com".into(), "me".into(), Instant::now());
        l.names.insert(1, name);
        assert_eq!(l.name_before(1, "accounts.example.com"), "me");
        assert_eq!(l.name_before(1, "example.org"), "");
        assert_eq!(l.name_before(2, "login.example.com"), "");
        l.forget(1);
        assert_eq!(l.name_before(1, "login.example.com"), "");
    }
}
