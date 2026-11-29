egui-winit 0.29.1 (MIT OR Apache-2.0, Copyright (c) 2018-2021 Emil Ernerfeldt), as published on crates.io, with
one change for Backline's phone app: Android's Back key (winit's `NamedKey::BrowserBack`) is passed on as egui's
`Key::Escape` instead of being dropped (src/lib.rs, `key_from_named_key`), so the app can go back a step.
