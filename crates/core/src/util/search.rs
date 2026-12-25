// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

pub fn make_search_term(patterns: &[&str]) -> Box<str> {
    let mut term = patterns.join("\0");

    if term.is_ascii() {
        term.make_ascii_lowercase();
    } else {
        term = term.to_lowercase();
    };

    term.into()
}
