//! Connect this app to a space, or manage which other apps have access.

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::*;
use threadlane_desktop::{Consequence, Part, Space, When};

use super::gap_line;
use crate::Desktop;
use crate::components::{button, card, field, heading, meta, section, status_badge};
use crate::icons::AppIcon;
use crate::tokens::{
    READING_WIDTH, ROW_RADIUS, SCROLLBAR_GUTTER, SM, SPACE_NAME_WIDTH, Status, TYPE_BODY, XS,
};

impl Desktop {
    pub(super) fn app_access(
        &self,
        space: &Space,
        when: &When,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let client_gap = space.gap(Part::Clients);
        let name = space.name.clone();
        let unpair = button(format!("unpair-{name}"))
            .ghost()
            .icon(AppIcon::Unlink)
            .label("Disconnect this app…")
            .accessibility_label(format!("Disconnect this app from {name}"))
            .tab_stop(true)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.confirm_action(Consequence::Unpair(name.clone()), window, cx);
            }));
        let name = space.name.clone();
        let mut paired = card(cx).gap_3().child(
            h_flex()
                .flex_wrap()
                .justify_between()
                .gap_3()
                .child(
                    v_flex()
                        .gap_1()
                        .flex_1()
                        .flex_basis(rems(12.))
                        .min_w_0()
                        .child(section("App access"))
                        .child(meta(
                            "Connect another Threadlane app to view and work in this space.",
                            cx,
                        ))
                        .children(
                            (client_gap.is_none() && space.clients.is_empty())
                                .then(|| meta("No other apps connected over the network.", cx)),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            button(format!("code-{name}"))
                                .icon(AppIcon::KeyRound)
                                .label("Invite an app")
                                .accessibility_label(format!("Invite an app to {name}"))
                                .tooltip("Generate a one-time code for another Threadlane app")
                                .tab_stop(true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.issue_code(name.clone(), cx);
                                })),
                        )
                        .child(unpair),
                ),
        );
        if let Some(gap) = client_gap {
            paired = paired.child(gap_line(&gap, "connected apps", &space.name, cx).py_1());
        }
        for client in &space.clients {
            let state = if client.is_active() {
                "Connected"
            } else {
                "Revoked"
            };
            paired = paired.child(
                h_flex()
                    .gap(SM)
                    .flex_wrap()
                    .justify_between()
                    .child(client.name.clone())
                    .child(
                        h_flex()
                            .gap(SM)
                            .child(status_badge(
                                state,
                                if client.is_active() {
                                    Status::Done
                                } else {
                                    Status::Failed
                                },
                                cx,
                            ))
                            .child(meta(when.moment(client.admitted_at), cx).text_right()),
                    ),
            );
        }

        if let Some(code) = self.state.code(&space.name) {
            let expires = code.expires_at;
            let code = code.code.clone();
            if expires > when.now {
                paired = paired.child(
                    card(cx)
                        .gap_2()
                        .child(section("App join code"))
                        .child(meta(
                            "On the other computer, open Add space → Join a space, then paste this code.",
                            cx,
                        ))
                        .child(meta(
                            format!("One-time code · expires at {}", when.time(expires)),
                            cx,
                        ))
                        .child(
                            button(format!("copy-app-code-{}", space.name))
                                .small()
                                .outline()
                                .label("Copy app join code")
                                .tab_stop(true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                                    this.state.copied("app join code");
                                    cx.notify();
                                })),
                        ),
                );
            } else {
                paired = paired.child(meta(
                    "App join code expired. Select Invite an app to create another.",
                    cx,
                ));
            }
        }
        paired.into_any_element()
    }

    /// Shared setup screen for first launch and adding another space.
    pub(crate) fn add_space(&self, cx: &mut Context<Self>) -> AnyElement {
        let first = self.state.spaces().is_empty();
        let content = v_flex()
            .w_full()
            .max_w(READING_WIDTH)
            .mx_auto()
            .gap(SM)
            .child(heading(if first {
                "Welcome to Threadlane"
            } else {
                "Add space"
            }))
            .child(meta(
                "Start a space on this computer, or join a space you already use elsewhere.",
                cx,
            ))
            .child(card(cx).child(self.join_form(cx)));
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .id("add-space")
            .overflow_y_scrollbar()
            .child(div().w_full().pr(SCROLLBAR_GUTTER).pb_4().child(content))
            .into_any_element()
    }

    fn choose_hub_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = selection.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.first() {
                        this.hub_dir.update(cx, |field, cx| {
                            field.set_value(path.display().to_string(), window, cx)
                        });
                    }
                }
                Ok(Err(error)) => {
                    this.state
                        .report(threadlane_desktop::Activity::Failed(error.to_string()));
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    fn join_form(&self, cx: &mut Context<Self>) -> Div {
        let remote = self.remote_pairing;
        let folder = !remote && self.custom_hub_folder;
        let choices = h_flex().gap(XS).flex_wrap().children(
            [
                ("create-space-mode", "Create a space", false),
                ("join-space-mode", "Join a space", true),
            ]
            .into_iter()
            .map(|(id, label, join)| {
                button(id)
                    .small()
                    .outline()
                    .label(label)
                    .tab_stop(true)
                    .selected(remote == join)
                    .disabled(self.join_pending)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remote_pairing = join;
                        this.join_error = None;
                        cx.notify();
                    }))
            }),
        );
        let mut form = v_flex().gap(SM).child(choices);
        if remote {
            form = form.child(meta(
                "On the connected computer, open the space menu → Space settings → App access → Invite an app.",
                cx,
            ))
            .child(meta("App join code", cx))
            .child(field(&self.join_code));
        }
        form = form
            .child(meta(
                if remote {
                    "Name on this computer"
                } else {
                    "Space name"
                },
                cx,
            ))
            .child(div().max_w(SPACE_NAME_WIDTH).child(field(&self.space_name)));
        if !remote {
            form = form.child(
                button("advanced-space-folder")
                    .ghost()
                    .small()
                    .self_start()
                    .tab_stop(true)
                    .label(if folder {
                        "Use the default folder"
                    } else {
                        "Use an existing local folder…"
                    })
                    .disabled(self.join_pending)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.custom_hub_folder = !this.custom_hub_folder;
                        this.join_error = None;
                        cx.notify();
                    })),
            );
        }
        if folder {
            let path = self.hub_dir.read(cx).value();
            form = form
                .child(meta(
                    "Select the folder used by the existing local space.",
                    cx,
                ))
                .child(
                    h_flex()
                        .gap(SM)
                        .child(div().min_w_0().flex_1().child(field(&self.hub_dir)))
                        .child(
                            button("choose-hub-directory")
                                .label("Choose folder…")
                                .tab_stop(true)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.choose_hub_directory(window, cx)
                                })),
                        ),
                );
            if !path.trim().is_empty() {
                let command = first_run_hub_command(
                    self.state.client_dir(),
                    &self.space_name.read(cx).value(),
                    &path,
                );
                form = form
                    .child(meta(
                        "If you manage this space from a terminal, make sure it’s running:",
                        cx,
                    ))
                    .child(
                        div()
                            .p(SM)
                            .whitespace_normal()
                            .text_size(TYPE_BODY)
                            .font_family(cx.theme().mono_font_family.clone())
                            .bg(cx.theme().muted)
                            .rounded(ROW_RADIUS)
                            .child(command),
                    );
            }
        }
        form.children(self.join_error.as_ref().map(|error| {
            div()
                .text_size(TYPE_BODY)
                .text_color(cx.theme().danger)
                .child(error.clone())
        }))
        .child(
            button("connect-space")
                .primary()
                .self_start()
                .tab_stop(true)
                .label(match (self.join_pending, remote, folder) {
                    (true, _, _) => "Connecting…",
                    (false, true, _) => "Join space",
                    (false, false, true) => "Connect local space",
                    (false, false, false) => "Create space",
                })
                .disabled(self.join_pending)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if remote {
                        this.join_space(cx);
                    } else {
                        this.pair_directory(cx);
                    }
                })),
        )
    }
}

/// Keep a worker invitation out of the app join flow.
pub(crate) fn join_input_error(name: &str, code: &str) -> Option<&'static str> {
    if code.starts_with("tlw1-") {
        Some(
            "That code adds a worker. To connect this app, use an app join code from Space settings → App access.",
        )
    } else if name.is_empty() || code.is_empty() {
        Some("Paste the app join code and give this space a name.")
    } else {
        None
    }
}

const SOCKET_FILE: &str = "hub.sock";

/// Trims the directory field from the pairing form and expands a leading `~/`.
/// Whitespace-only input means "use the suggested space directory".
pub(crate) fn parse_hub_dir(
    raw: &str,
    home: Option<&std::ffi::OsStr>,
) -> Option<std::path::PathBuf> {
    let path = raw.trim();
    if path.is_empty() {
        return None;
    }
    // `~` is the shell's; expand it here as the shell would have.
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => Some(std::path::PathBuf::from(home).join(rest)),
        _ => Some(std::path::PathBuf::from(path)),
    }
}

fn shell_quote_path(path: &str) -> String {
    let safe = !path.is_empty()
        && path.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'/' | b'.' | b'_' | b'-' | b'~' | b':' | b'@' | b'+' | b'='
                )
        });
    if safe {
        return path.to_owned();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return format!("~/'{}'", rest.replace('\'', "'\\''"));
    }
    format!("'{}'", path.replace('\'', "'\\''"))
}

fn hub_run_command(dir: &str) -> String {
    format!("threadlane-hub --data-dir {} run", shell_quote_path(dir))
}

/// The command shown in Step 2 of the first-run screen so it matches the folder
/// Step 1 will pair: the explicit directory if entered, otherwise the suggested
/// `<client-root>/spaces/<name>` directory.
pub(crate) fn first_run_hub_command(
    client_dir: Option<&std::path::Path>,
    space_name: &str,
    hub_dir: &str,
) -> String {
    let entered = hub_dir.trim();
    if !entered.is_empty() {
        let path = std::path::Path::new(entered);
        let dir = if path.file_name() == Some(std::ffi::OsStr::new(SOCKET_FILE))
            && !parse_hub_dir(entered, std::env::var_os("HOME").as_deref())
                .as_deref()
                .unwrap_or(path)
                .is_dir()
        {
            match path.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => parent.display().to_string(),
                _ => ".".to_owned(),
            }
        } else {
            entered.to_owned()
        };
        return hub_run_command(&dir);
    }
    if let Some(root) = client_dir {
        let dirs = threadlane_client::ClientDirs::new(root);
        let dir = dirs
            .space_dir(space_name.trim())
            .or_else(|_| dirs.space_dir("work"));
        if let Ok(dir) = dir {
            return hub_run_command(&dir.display().to_string());
        }
    }
    hub_run_command("~/threadlane/work")
}

/// Status message after pairing a local directory: if no hub is running there
/// yet, prints the command to start one.
pub(crate) fn paired_directory_message(
    name: &str,
    data_dir: Option<&std::path::Path>,
    hub_running: bool,
) -> String {
    if !hub_running && let Some(dir) = data_dir {
        return format!(
            "Paired {name}. Start a hub with: {}",
            hub_run_command(&dir.display().to_string())
        );
    }
    format!("Paired {name}.")
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};

    use threadlane_client::{ClientCore, ClientDirs, ClientError, Reach};

    use super::{SOCKET_FILE, first_run_hub_command, paired_directory_message, parse_hub_dir};

    #[test]
    fn an_app_code_and_worker_code_are_not_interchangeable() {
        assert!(
            super::join_input_error("Work", "tlw1-worker")
                .unwrap()
                .contains("adds a worker")
        );
        assert!(super::join_input_error("Work", "").is_some());
        assert!(super::join_input_error("", "tl1-app").is_some());
        assert!(super::join_input_error("Work", "tl1-app").is_none());
    }

    #[test]
    fn first_run_command_matches_the_suggested_or_entered_directory() {
        let client = Path::new("/Users/alice/.config/threadlane");
        assert_eq!(
            first_run_hub_command(Some(client), "", ""),
            "threadlane-hub --data-dir /Users/alice/.config/threadlane/spaces/work run"
        );
        assert_eq!(
            first_run_hub_command(Some(client), "personal", "   "),
            "threadlane-hub --data-dir /Users/alice/.config/threadlane/spaces/personal run"
        );
        assert_eq!(
            first_run_hub_command(Some(client), "..", ""),
            "threadlane-hub --data-dir /Users/alice/.config/threadlane/spaces/work run"
        );
        assert_eq!(
            first_run_hub_command(Some(client), "work", "  ~/threadlane/custom  "),
            "threadlane-hub --data-dir ~/threadlane/custom run"
        );
        assert_eq!(
            first_run_hub_command(Some(client), "work", "/srv/work/hub.sock"),
            "threadlane-hub --data-dir /srv/work run"
        );
        let spaced = Path::new("/Users/alice/Application Support/threadlane");
        assert_eq!(
            first_run_hub_command(Some(spaced), "work", ""),
            "threadlane-hub --data-dir '/Users/alice/Application Support/threadlane/spaces/work' run"
        );
        assert_eq!(
            first_run_hub_command(None, "work", ""),
            "threadlane-hub --data-dir ~/threadlane/work run"
        );
    }

    #[test]
    fn first_run_command_keeps_an_existing_directory_named_hub_sock() {
        let temp = tempfile::tempdir().unwrap();
        let sock_dir = temp.path().join(SOCKET_FILE);
        std::fs::create_dir(&sock_dir).unwrap();
        let entered = sock_dir.display().to_string();
        assert_eq!(
            first_run_hub_command(Some(temp.path()), "work", &entered),
            format!(
                "threadlane-hub --data-dir {} run",
                super::shell_quote_path(&entered)
            )
        );
    }

    #[test]
    fn local_space_uses_the_default_folder_and_keeps_collision_protection() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = ClientDirs::new(temp.path().join("client"));
        let mut core = ClientCore::load(dirs.clone()).unwrap();

        // Step 1: pair with a blank directory to create the suggested folder.
        let parsed = parse_hub_dir("   ", None);
        assert_eq!(parsed, None);
        core.pair_directory("work", parsed).unwrap();

        let suggested = dirs.space_dir("work").unwrap();
        assert!(suggested.is_dir());
        let expected_cmd = first_run_hub_command(Some(&dirs.root), "work", "");
        assert_eq!(
            paired_directory_message("work", Some(&suggested), false),
            format!("Paired work. Start a hub with: {expected_cmd}")
        );

        // Step 2: start the hub in that folder (which creates hub.sock inside it).
        std::fs::create_dir_all(&suggested).unwrap();
        let socket = suggested.join(SOCKET_FILE);
        let _listener = UnixListener::bind(&socket).unwrap();
        assert_eq!(core.hubs().len(), 1);
        assert_eq!(core.hubs()[0].reach, Reach::Socket { socket });

        // Implicit pairing still refuses an already-existing suggested folder.
        let taken = dirs.space_dir("taken").unwrap();
        std::fs::create_dir_all(&taken).unwrap();
        assert!(matches!(
            core.pair_directory("taken", None),
            Err(ClientError::DirectoryTaken(path)) if path == taken
        ));
    }

    #[test]
    fn paired_directory_message_prompts_to_start_a_hub_when_none_is_running() {
        let dir = Path::new("/Users/alice/.config/threadlane/spaces/work");
        assert_eq!(
            paired_directory_message("work", Some(dir), false),
            "Paired work. Start a hub with: threadlane-hub --data-dir /Users/alice/.config/threadlane/spaces/work run"
        );
        assert_eq!(
            paired_directory_message("work", Some(dir), true),
            "Paired work."
        );
        assert_eq!(
            paired_directory_message("work", None, false),
            "Paired work."
        );
    }

    #[test]
    fn parse_hub_dir_trims_whitespace_and_expands_home() {
        let home = Some(OsStr::new("/Users/alice"));
        assert_eq!(parse_hub_dir("", home), None);
        assert_eq!(parse_hub_dir("   \t\n ", home), None);
        assert_eq!(
            parse_hub_dir("  ~/threadlane/work  ", home),
            Some(PathBuf::from("/Users/alice/threadlane/work"))
        );
        assert_eq!(
            parse_hub_dir("  /srv/my space/hub  ", home),
            Some(PathBuf::from("/srv/my space/hub"))
        );
    }
}
