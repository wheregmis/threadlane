# Threadlane 0.2.3

For Apple silicon Macs and Linux. [Installation instructions](https://github.com/wheregmis/threadlane#install).
The Rust app stays on v0.1.84.

- Long chats and lists scroll more smoothly. Changing pages stops the wait for earlier messages, and unseen runs are counted correctly ([#1117](https://github.com/wheregmis/threadlane/pull/1117)).
- Icon buttons are easier to read, long names fit better, and run choices explain what they do ([#1118](https://github.com/wheregmis/threadlane/pull/1118)).
- Inbox groups duplicate warnings and explains decision scope. Chat keeps unseen replies unread until you reach the bottom.
- Team shows project placement. Queued tasks show intended machines and reasons for waiting. Portable work accounts for shared Local slots. Approved Lead steps respect routing, and macOS CPU sampling handles unavailable readings.
- Restored boards retain decision history without replaying approvals or merges. Stopped or revised questions reject stale answers. CLI approvals, declines and answers require the current decision ID from inbox. Linked boards require protocol 36. Finish outstanding decisions before upgrading the host and all linked clients together. Mixed versions reject sync. Reconnect and refresh before answering or using Fix. If a coordinated upgrade is unavailable, stay on the previous matching builds.
