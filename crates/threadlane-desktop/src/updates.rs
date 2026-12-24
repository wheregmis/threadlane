//! The user-initiated update flow in App Settings and Space Settings.

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use threadlane_core::client::HubUpdate;
use threadlane_updater::Component;

use threadlane_updater::cli::Earlier;

use threadlane_client::ClientError;
use threadlane_core::model::BackendKind;
use threadlane_desktop::{Activity, CliUpdateState, Consequence};

use crate::Desktop;
use crate::components::{button, meta};
use crate::tokens::{FORM_WIDTH, MD, SM, XS};

#[derive(Debug)]
pub(crate) enum UpdateState {
    Checking,
    Available(String),
    Installing(String),
    Current,
    Installed(String),
    Failed(String),
}

impl Desktop {
    pub(crate) fn update_controls(
        &self,
        space: Option<&str>,
        hub_version: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let scope = space.map(str::to_owned);
        let mut controls = v_flex().gap(XS);
        if space.map_or(!self.desktop_updatable, |_| hub_version.is_none()) {
            return controls.child(meta(
                "In-app updates require an official release package.",
                cx,
            ));
        }

        let (label, status, install, busy) = match self.updates.get(&scope) {
            Some(UpdateState::Checking) => ("Checking for updates…", None, None, true),
            Some(UpdateState::Available(version)) => (
                if space.is_some() {
                    "Update and restart hub"
                } else {
                    "Update and restart app"
                },
                Some(if space.is_some() {
                    format!(
                        "Version {version} is available. The hub will stop active runs as it restarts."
                    )
                } else {
                    format!("Version {version} is available.")
                }),
                Some(version.clone()),
                false,
            ),
            Some(UpdateState::Installing(version)) => (
                "Updating…",
                Some(format!("Installing version {version} and restarting.")),
                None,
                true,
            ),
            state => (
                "Check for updates",
                match state {
                    Some(UpdateState::Current) => Some("You're up to date.".to_owned()),
                    Some(UpdateState::Installed(version)) => {
                        Some(format!("Hub restarted on version {version}."))
                    }
                    Some(UpdateState::Failed(error)) => Some(error.clone()),
                    _ => None,
                },
                None,
                false,
            ),
        };
        let id = SharedString::from(format!("update-release-{space:?}"));
        if let Some(status) = status {
            controls = controls.child(meta(status, cx));
        }
        controls.child(
            div().child(
                button(id)
                    .outline()
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_release(scope.clone(), install.clone(), cx);
                    })),
            ),
        )
    }

    fn update_release(
        &mut self,
        space: Option<String>,
        version: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.updates.get(&space),
            Some(UpdateState::Checking | UpdateState::Installing(_))
        ) {
            return;
        }
        let installing = version.is_some();
        self.updates.insert(
            space.clone(),
            version
                .clone()
                .map_or(UpdateState::Checking, UpdateState::Installing),
        );
        cx.notify();

        let core = self.core.clone();
        let target = space.clone();
        self.run(
            async move {
                if let Some(space) = target {
                    let request =
                        version.map_or(HubUpdate::Check, |version| HubUpdate::Install { version });
                    let update = core.read().await.update_hub(&space, request);
                    return update.await.map_err(|error| error.to_string());
                }
                tokio::task::spawn_blocking(move || {
                    if let Some(version) = version {
                        let installed = Component::Desktop.install(&version)?;
                        threadlane_updater::relaunch_desktop(&installed)?;
                        Ok(Some(version))
                    } else {
                        Component::Desktop.check()
                    }
                })
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| format!("{error:#}"))
            },
            move |this, result, cx| {
                let state = match result {
                    Ok(Some(_)) if installing && space.is_none() => {
                        cx.quit();
                        return;
                    }
                    Ok(Some(version)) if installing => {
                        this.refresh(cx);
                        UpdateState::Installed(version)
                    }
                    Ok(Some(version)) => UpdateState::Available(version),
                    Ok(None) => UpdateState::Current,
                    Err(error) => UpdateState::Failed(error),
                };
                this.updates.insert(space, state);
            },
            cx,
        );
    }

    /// For each CLI an older installer left, what it is and a button that
    /// asks to update it.
    pub(crate) fn cli_update_controls(&self, cx: &mut Context<Self>) -> Vec<Div> {
        self.earlier_clis
            .iter()
            .enumerate()
            .map(|(index, earlier)| {
                let action = Consequence::UpdateCli(earlier.clone());
                v_flex()
                    .gap(XS)
                    .child(meta(
                        format!(
                            "The threadlane CLI at {} came from an older installer, so updates leave it on its build.",
                            earlier.path().display()
                        ),
                        cx,
                    ))
                    .child(
                        div().child(
                            button(SharedString::from(format!("update-cli-{index}")))
                                .outline()
                                .label("Update CLI…")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.confirm_action(action.clone(), window, cx);
                                })),
                        ),
                    )
            })
            .collect()
    }

    /// On macOS, a button to point the app at a CLI an older installer put
    /// in a custom `THREADLANE_BIN_DIR`, which the app cannot find itself.
    pub(crate) fn cli_folder_control(&self, cx: &mut Context<Self>) -> Option<Div> {
        cfg!(target_os = "macos").then(|| {
            v_flex()
                .gap(XS)
                .child(meta(
                    "Installed the threadlane CLI in another folder with an older install.sh? Choose that folder so updates keep it on this app's build.",
                    cx,
                ))
                .child(
                    div().child(
                        button("choose-cli-folder")
                            .outline()
                            .label("Choose CLI folder…")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_cli_folder(window, cx);
                            })),
                    ),
                )
        })
    }

    /// Asks for the folder of a CLI an older installer left and, when it
    /// is one, asks to update it as [Self::cli_update_controls] does.
    fn choose_cli_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = selection.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let dir = match result {
                    Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                        Some(dir) => dir,
                        None => return,
                    },
                    Ok(Err(error)) => {
                        this.state.report(Activity::Failed(error.to_string()));
                        cx.notify();
                        return;
                    }
                    _ => return,
                };
                match crate::local_hub::earlier_cli_in(&dir) {
                    Ok(earlier) => {
                        if !this
                            .earlier_clis
                            .iter()
                            .any(|other| other.path() == earlier.path())
                        {
                            this.earlier_clis.push(earlier.clone());
                        }
                        this.confirm_action(Consequence::UpdateCli(earlier), window, cx);
                    }
                    Err(why) => this.state.report(Activity::Failed(why)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Updates the CLI an older installer left (`earlier`), once you
    /// confirmed, and says what was done.
    pub(crate) fn update_cli(&mut self, earlier: Earlier, cx: &mut Context<Self>) {
        let target = earlier.clone();
        self.run(
            async move {
                tokio::task::spawn_blocking(move || crate::local_hub::repair_cli(&target))
                    .await
                    .map_err(|error| error.to_string())
                    .flatten()
            },
            move |this, result, cx| {
                if result.is_ok() {
                    this.earlier_clis
                        .retain(|other| other.path() != earlier.path());
                }
                this.state.report(match result {
                    Ok(text) => Activity::Done(text),
                    Err(text) => Activity::Failed(text),
                });
                cx.notify();
            },
            cx,
        );
    }
}

/// How long the app waits between asks while a backend CLI update runs.
const CLI_UPDATE_POLL: std::time::Duration = std::time::Duration::from_secs(3);

impl Desktop {
    /// Once per launch, asks each space's hub which backend CLIs have a
    /// newer version (T-0890), and opens the popup when one is new. A hub
    /// that cannot answer (unreachable, or older than this check) is left
    /// alone: the check never gets in the way.
    pub(crate) fn check_backend_clis(&mut self, spaces: &[String], cx: &mut Context<Self>) {
        for space in spaces {
            if !self.state.begin_cli_check(space) {
                continue;
            }
            let core = self.core.clone();
            let space = space.clone();
            self.run(
                async move {
                    let versions = core.read().await.backend_cli_versions(Some(&space)).await;
                    (space, versions)
                },
                |this, (space, versions), cx| match versions {
                    Ok(versions) => {
                        if this.state.cli_versions_checked(&space, &versions) {
                            this.open_cli_updates = true;
                            cx.notify();
                        }
                    }
                    // Say nothing; a hub that was briefly unreachable is
                    // asked again at the next refresh.
                    Err(ClientError::Unreachable { .. }) => {
                        this.state.cli_check_unreachable(&space);
                    }
                    // Older than this check, or otherwise unable: say nothing.
                    Err(_) => {}
                },
                cx,
            );
        }
    }

    /// Opens the popup listing the backend CLIs with a newer version, unless
    /// a dialog is already open; then it waits for the next render.
    pub(crate) fn open_cli_updates_if_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open_cli_updates || window.has_active_dialog(cx) {
            return;
        }
        self.open_cli_updates = false;
        if !self.state.cli_updates_shown() {
            return;
        }
        let view = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let Some(desktop) = view.upgrade() else {
                return dialog;
            };
            let rows = desktop.read(cx).state.cli_update_rows().to_vec();
            let several = rows
                .iter()
                .any(|row| rows.first().is_some_and(|first| first.space != row.space));
            let mut list = v_flex().gap(MD);
            for (index, row) in rows.into_iter().enumerate() {
                let name = if several {
                    format!("{} in {}", row.backend, row.space)
                } else {
                    row.backend.to_string()
                };
                let mut actions = h_flex().gap(SM);
                if matches!(
                    row.state,
                    CliUpdateState::Offered
                        | CliUpdateState::Failed(_)
                        | CliUpdateState::Unchanged(_)
                ) {
                    let skip = view.clone();
                    let (space, backend) = (row.space.clone(), row.backend);
                    actions = actions.child(
                        button(SharedString::from(format!("skip-cli-{index}")))
                            .ghost()
                            .label("Skip this version")
                            .on_click(move |_, window, cx| {
                                let left = skip.update(cx, |this, cx| {
                                    this.state.skip_cli_version(&space, backend);
                                    cx.notify();
                                    this.state.cli_updates_shown()
                                });
                                if matches!(left, Ok(false)) {
                                    window.close_dialog(cx);
                                }
                            }),
                    );
                }
                if matches!(
                    row.state,
                    CliUpdateState::Offered | CliUpdateState::Failed(_)
                ) {
                    let update = view.clone();
                    let (space, backend) = (row.space.clone(), row.backend);
                    actions = actions.child(
                        button(SharedString::from(format!("update-cli-{index}")))
                            .primary()
                            .label(if matches!(row.state, CliUpdateState::Failed(_)) {
                                "Try again"
                            } else {
                                "Update"
                            })
                            .on_click(move |_, _, cx| {
                                let _gone = update.update(cx, |this, cx| {
                                    this.update_backend_cli(space.clone(), backend, cx);
                                });
                            }),
                    );
                }
                list = list.child(
                    h_flex()
                        .justify_between()
                        .gap(MD)
                        .child(
                            v_flex()
                                .min_w_0()
                                .gap(XS)
                                .child(name)
                                .child(meta(row.status(), cx)),
                        )
                        .child(actions),
                );
            }
            let later = view.clone();
            let closed = view.clone();
            dialog
                .title("Agent CLI updates")
                .width(FORM_WIDTH)
                .on_close(move |_, _, cx| {
                    let _gone = closed.update(cx, |this, cx| {
                        this.state.dismiss_cli_updates();
                        cx.notify();
                    });
                })
                .child(
                    v_flex()
                        .gap(MD)
                        .child(meta(
                            "Newer versions list newer models. After an update, Threadlane syncs the models again.",
                            cx,
                        ))
                        .child(list),
                )
                .footer(
                    h_flex().justify_end().child(
                        button("cli-updates-later")
                            .label("Later")
                            .on_click(move |_, window, cx| {
                                let _gone = later.update(cx, |this, cx| {
                                    this.state.dismiss_cli_updates();
                                    cx.notify();
                                });
                                window.close_dialog(cx);
                            }),
                    ),
                )
        });
    }

    /// Asks `space`'s hub to run `backend`'s own update command, which the
    /// owner just confirmed, then follows it until it ends.
    fn update_backend_cli(&mut self, space: String, backend: BackendKind, cx: &mut Context<Self>) {
        if !self.state.cli_update_started(&space, backend) {
            return;
        }
        cx.notify();
        let core = self.core.clone();
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .update_backend_cli(Some(&space), backend)
                    .await
                    .map_err(|error| threadlane_desktop::describe(&error));
                (space, result)
            },
            move |this, (space, result), cx| match result {
                Ok(versions) => this.apply_cli_progress(&space, &versions, cx),
                Err(error) => {
                    this.state
                        .cli_update_refused(&space, backend, error.clone());
                    this.state.report(Activity::Failed(format!(
                        "Could not update the {backend} CLI in {space}: {error}"
                    )));
                }
            },
            cx,
        );
    }

    /// Takes a progress answer: reports each update that ended, syncs the
    /// models of a space where one finished, and asks again while one runs.
    fn apply_cli_progress(
        &mut self,
        space: &str,
        versions: &[threadlane_core::cli_update::CliVersion],
        cx: &mut Context<Self>,
    ) {
        let progress = self.state.cli_update_progress(space, versions);
        for (backend, version) in &progress.updated {
            self.state.report(Activity::Done(match version {
                Some(version) => {
                    format!("Updated the {backend} CLI in {space} to {version}. Syncing models…")
                }
                None => format!("Updated the {backend} CLI in {space}. Syncing models…"),
            }));
        }
        for (backend, version) in &progress.unchanged {
            self.state.report(Activity::Done(format!(
                "The {backend} CLI in {space} is still at {version}; its install channel has nothing newer."
            )));
        }
        for (backend, error) in &progress.failed {
            self.state.report(Activity::Failed(format!(
                "Could not update the {backend} CLI in {space}: {error}"
            )));
        }
        if !progress.updated.is_empty() {
            self.sync_models_soon(space.to_owned(), cx);
        }
        if progress.running {
            self.poll_cli_updates(space.to_owned(), cx);
        }
        cx.notify();
    }

    fn poll_cli_updates(&mut self, space: String, cx: &mut Context<Self>) {
        let core = self.core.clone();
        self.run(
            async move {
                tokio::time::sleep(CLI_UPDATE_POLL).await;
                let versions = core.read().await.backend_cli_versions(Some(&space)).await;
                (space, versions)
            },
            |this, (space, versions), cx| match versions {
                Ok(versions) => this.apply_cli_progress(&space, &versions, cx),
                // The hub may be busy or briefly unreachable: ask again.
                Err(_) => {
                    if this.state.cli_updating(&space) {
                        this.poll_cli_updates(space, cx);
                    }
                }
            },
            cx,
        );
    }
}

#[cfg(test)]
mod cli_update_popup_tests {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext, gpui};
    use threadlane_core::cli_update::CliVersion;
    use threadlane_core::model::BackendKind;
    use threadlane_desktop::{AppState, CliUpdateState};

    use crate::screens::lead_presence_ui_tests::test_desktop;

    fn offered(state: &mut AppState) {
        let versions = [
            BackendKind::Claude,
            BackendKind::Codex,
            BackendKind::Opencode,
        ]
        .map(|backend| CliVersion {
            backend,
            installed: Some("1.0.0".into()),
            latest: Some("1.1.0".into()),
            updatable: true,
            update: None,
        });
        assert!(state.cli_versions_checked("work", &versions));
    }

    fn frame(cx: &mut TestAppContext, window: gpui_kit::WindowHandle<gpui_kit::base::Root>) {
        let _ = cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_popup_lists_offered_updates_and_skip_or_a_refused_update_shows(cx: &mut TestAppContext) {
        let mut state = AppState::paired(["work"]);
        offered(&mut state);
        let (_dir, _rt, window, view) = test_desktop(cx, state, crate::Screen::Home);
        view.update(cx, |this, cx| {
            this.open_cli_updates = true;
            cx.notify();
        });
        frame(cx, window);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.has_active_dialog(cx));
            for id in [
                "update-cli-0",
                "skip-cli-0",
                "update-cli-1",
                "cli-updates-later",
            ] {
                assert!(window.try_find(id).is_some(), "{id} is shown");
            }
        })
        .unwrap();
        assert!(!view.read_with(cx, |this, _| this.open_cli_updates));

        // Skip remembers the version and drops the row.
        let _ = cx.update_window(window.into(), |_, window, cx| {
            window.click("skip-cli-0", cx)
        });
        frame(cx, window);
        view.read_with(cx, |this, _| {
            assert_eq!(
                this.state.skipped_cli_version(BackendKind::Claude),
                Some("1.1.0")
            );
            assert_eq!(this.state.cli_update_rows().len(), 2);
        });

        // No hub answers here, so the update is refused and can be tried again.
        let _ = cx.update_window(window.into(), |_, window, cx| {
            window.click("update-cli-0", cx)
        });
        for _ in 0..20 {
            frame(cx, window);
            if view.read_with(cx, |this, _| {
                matches!(
                    this.state.cli_update_rows()[0].state,
                    CliUpdateState::Failed(_)
                )
            }) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        view.read_with(cx, |this, _| {
            let row = &this.state.cli_update_rows()[0];
            assert_eq!(row.backend, BackendKind::Codex);
            assert!(matches!(row.state, CliUpdateState::Failed(_)), "{row:?}");
        });

        // Skip on a failed row drops it too, not only offered rows.
        let _ = cx.update_window(window.into(), |_, window, cx| {
            window.click("skip-cli-0", cx)
        });
        frame(cx, window);
        view.read_with(cx, |this, _| {
            assert_eq!(
                this.state.skipped_cli_version(BackendKind::Codex),
                Some("1.1.0")
            );
            let rows = this.state.cli_update_rows();
            assert_eq!(rows.len(), 1, "{rows:?}");
            assert_eq!(rows[0].backend, BackendKind::Opencode);
        });

        // Later closes the popup; nothing is skipped.
        let _ = cx.update_window(window.into(), |_, window, cx| {
            window.click("cli-updates-later", cx)
        });
        frame(cx, window);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(!window.has_active_dialog(cx));
        })
        .unwrap();
        view.read_with(cx, |this, _| {
            assert!(!this.state.cli_updates_shown());
            assert_eq!(this.state.skipped_cli_version(BackendKind::Opencode), None);
        });
        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }

    /// A model sync asked for after an update while another sync runs is
    /// queued, not dropped, so the updated CLI's models still appear.
    #[gpui_kit::test]
    fn a_sync_after_an_update_waits_for_the_one_running(cx: &mut TestAppContext) {
        let mut state = AppState::paired(["work"]);
        state.models_syncing = true;
        let (_dir, _rt, window, view) = test_desktop(cx, state, crate::Screen::Home);
        view.update(cx, |this, cx| this.sync_models_soon("work".into(), cx));
        view.update(cx, |this, _| {
            assert!(this.state.models_syncing);
            assert_eq!(this.state.take_queued_model_sync().as_deref(), Some("work"));
        });
        let _ = cx.update_window(window.into(), |_, window, _| window.remove_window());
    }
}
