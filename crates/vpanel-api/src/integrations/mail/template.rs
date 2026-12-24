use super::Email;
use askama_escape::{Html, escape};

pub(super) const LOGO_ID: &str = "vertex-mark@vpanel";
const LOGO: &[u8] = include_bytes!("vertex.png");

pub(crate) struct ActionTemplate {
    pub path: &'static str,
    pub subject: String,
    pub heading: &'static str,
    pub body: String,
    pub button: &'static str,
    pub notice: &'static str,
}

pub(super) struct EmailBody {
    pub text: String,
    pub html: String,
    pub logo: Option<&'static [u8]>,
}

impl Email {
    pub(super) fn render(&self, link: &str, show_branding: bool) -> EmailBody {
        let action = &self.action;
        let lifetime = match self.lifetime_seconds {
            3600 => "1 hour".to_owned(),
            seconds if seconds % 3600 == 0 => format!("{} hours", seconds / 3600),
            seconds => format!("{} minutes", seconds / 60),
        };
        let mut text = format!(
            "{}\n\n{}\n\n{}\n\n{}\n{link}\n\nThis link expires in {lifetime}.\n\n{}",
            self.panel, action.heading, action.body, action.button, action.notice
        );

        let mut mark = String::new();
        let mut credit = "";
        if show_branding {
            mark = format!(
                r#"<img src="cid:{LOGO_ID}" alt="" width="34" height="40" style="display:block;margin:0 auto 16px;border:0;">"#
            );
            credit = "Powered by vPanel";
            text.push_str("\n\n—\n");
            text.push_str(credit);
        }

        // Only the inline mark is markup. Never substitute values into an already rendered email.
        let html = format!(
            include_str!("action.html"),
            subject = escape(&action.subject, Html),
            panel = escape(&self.panel, Html),
            heading = escape(action.heading, Html),
            body = escape(&action.body, Html),
            button = escape(action.button, Html),
            link = escape(link, Html),
            notice = escape(action.notice, Html),
            lifetime = lifetime,
            mark = mark,
            credit = credit,
        );
        EmailBody {
            text,
            html,
            logo: show_branding.then_some(LOGO),
        }
    }
}
