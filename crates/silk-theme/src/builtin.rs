use crate::color::Color;
use crate::groups::{StatusColors, SyntaxColors, TerminalColors, UiColors};
use crate::theme::Theme;

impl Theme {
    /// Every built-in theme, Mocha Dark (the default) first.
    pub fn builtins() -> [Theme; 6] {
        [
            Theme::mocha_dark(),
            Theme::mocha_light(),
            Theme::obsidian_dark(),
            Theme::obsidian_light(),
            Theme::dark(),
            Theme::light(),
        ]
    }

    pub fn dark() -> Self {
        Self {
            name: "Silk Dark".to_string(),
            ui: UiColors {
                background: Color::hex(0x0F172A),
                panel: Color::hex(0x1E293B),
                elevated: Color::hex(0x273449),
                hover: Color::hex(0x334155),
                active: Color::hex(0x334155),
                border: Color::hex(0x334155),
                text: Color::hex(0xF1F5F9),
                text_secondary: Color::hex(0xCBD5E1),
                text_muted: Color::hex(0x94A3B8),
                disabled_text: Color::hex(0x94A3B8),
                accent: Color::hex(0x3B82F6),
                accent_hover: Color::hex(0x60A5FA),
                accent_pressed: Color::hex(0x4A8CF7),
                accent_text: Color::hex(0x0F172A),
                selection: Color::hex(0x172554),
                cursor: Color::hex(0x60A5FA),
                line_highlight: Color::hex(0x1E293B),
            },
            syntax: SyntaxColors {
                keyword: Color::hex(0xC084FC),
                string: Color::hex(0x86EFAC),
                comment: Color::hex(0x8795AB),
                function: Color::hex(0x60A5FA),
                type_name: Color::hex(0x5EEAD4),
                number: Color::hex(0xFDBA74),
                constant: Color::hex(0xFDE68A),
                attribute: Color::hex(0xA5B4FC),
                macro_name: Color::hex(0xF9A8D4),
                operator: Color::hex(0xCBD5E1),
            },
            status: StatusColors {
                error: Color::hex(0xF87171),
                warning: Color::hex(0xFACC15),
                success: Color::hex(0x4ADE80),
                info: Color::hex(0x60A5FA),
                debug: Color::hex(0xC084FC),
                diff_added_bg: Color::hex(0x162F34),
                diff_removed_bg: Color::hex(0x2B2233),
                diff_modified_bg: Color::hex(0x2B2D27),
            },
            terminal: TerminalColors {
                ansi: [
                    0x1E293B, 0xF87171, 0x4ADE80, 0xFACC15, 0x60A5FA, 0xC084FC, 0x22D3EE, 0xE2E8F0,
                    0x64748B, 0xFCA5A5, 0x86EFAC, 0xFDE047, 0x93C5FD, 0xD8B4FE, 0x67E8F9, 0xF8FAFC,
                ]
                .map(Color::hex),
            },
        }
    }

    pub fn light() -> Self {
        Self {
            name: "Silk Light".to_string(),
            ui: UiColors {
                background: Color::hex(0xF8FAFC),
                panel: Color::hex(0xF1F5F9),
                elevated: Color::hex(0xFFFFFF),
                hover: Color::hex(0xE2E8F0),
                active: Color::hex(0xCBD5E1),
                border: Color::hex(0xCBD5E1),
                text: Color::hex(0x0F172A),
                text_secondary: Color::hex(0x334155),
                text_muted: Color::hex(0x475569),
                disabled_text: Color::hex(0x475569),
                accent: Color::hex(0x2563EB),
                accent_hover: Color::hex(0x1D4ED8),
                accent_pressed: Color::hex(0x1E40AF),
                accent_text: Color::hex(0xFFFFFF),
                selection: Color::hex(0xBFDBFE),
                cursor: Color::hex(0x2563EB),
                line_highlight: Color::hex(0xE2E8F0),
            },
            syntax: SyntaxColors {
                keyword: Color::hex(0x7E22CE),
                string: Color::hex(0x126C33),
                comment: Color::hex(0x525F72),
                function: Color::hex(0x1D4ED8),
                type_name: Color::hex(0x0D6962),
                number: Color::hex(0xA7380A),
                constant: Color::hex(0x974608),
                attribute: Color::hex(0x4338CA),
                macro_name: Color::hex(0xB41758),
                operator: Color::hex(0x475569),
            },
            status: StatusColors {
                error: Color::hex(0xB91C1C),
                warning: Color::hex(0x9F6107),
                success: Color::hex(0x15803D),
                info: Color::hex(0x1D4ED8),
                debug: Color::hex(0x7E22CE),
                diff_added_bg: Color::hex(0xDDEBE5),
                diff_removed_bg: Color::hex(0xF0DFE1),
                diff_modified_bg: Color::hex(0xEEE8DF),
            },
            terminal: TerminalColors {
                ansi: [
                    0x0F172A, 0xB91C1C, 0x15803D, 0xA16207, 0x1D4ED8, 0x7E22CE, 0x0E7490, 0x94A3B8,
                    0x64748B, 0xDC2626, 0x16A34A, 0xCA8A04, 0x2563EB, 0x9333EA, 0x0891B2, 0x334155,
                ]
                .map(Color::hex),
            },
        }
    }

    pub fn mocha_dark() -> Self {
        Self {
            name: "Mocha Dark".to_string(),
            ui: UiColors {
                background: Color::hex(0x211F1D),
                panel: Color::hex(0x2A2725),
                elevated: Color::hex(0x34302D),
                hover: Color::hex(0x3E3935),
                active: Color::hex(0x3E3935),
                border: Color::hex(0x4A453F),
                text: Color::hex(0xF3ECE5),
                text_secondary: Color::hex(0xC5B7AB),
                text_muted: Color::hex(0xAA9A8D),
                disabled_text: Color::hex(0xAA9A8D),
                accent: Color::hex(0xD6A27C),
                accent_hover: Color::hex(0xE4B58F),
                accent_pressed: Color::hex(0xC28D65),
                accent_text: Color::hex(0x30231A),
                selection: Color::hex(0x523C2D),
                cursor: Color::hex(0xD6A27C),
                line_highlight: Color::hex(0x2D2723),
            },
            syntax: SyntaxColors {
                keyword: Color::hex(0xE8B27F),
                string: Color::hex(0xD9A5B6),
                comment: Color::hex(0xBCADA0),
                function: Color::hex(0x9FC5DF),
                type_name: Color::hex(0xB7D3BC),
                number: Color::hex(0xE6A08A),
                constant: Color::hex(0xE9C77D),
                attribute: Color::hex(0xD6A27C),
                macro_name: Color::hex(0xD6A27C),
                operator: Color::hex(0xD4C8BC),
            },
            status: StatusColors {
                error: Color::hex(0xF08A7E),
                warning: Color::hex(0xE5B85C),
                success: Color::hex(0x9CC9A0),
                info: Color::hex(0x8DBBD6),
                debug: Color::hex(0xD9A5B6),
                diff_added_bg: Color::hex(0x353A32),
                diff_removed_bg: Color::hex(0x42302D),
                diff_modified_bg: Color::hex(0x403727),
            },
            terminal: TerminalColors {
                ansi: [
                    0x352D28, 0xF08A7E, 0x9CC9A0, 0xE5B85C, 0x8DBBD6, 0xD9A5B6, 0x8FCBC3, 0xC5B7AB,
                    0xAA9A8D, 0xF7A89E, 0xB7D3BC, 0xE9C77D, 0x9FC5DF, 0xE3BFCB, 0xA9DAD3, 0xF3ECE5,
                ]
                .map(Color::hex),
            },
        }
    }

    pub fn mocha_light() -> Self {
        Self {
            name: "Mocha Light".to_string(),
            ui: UiColors {
                background: Color::hex(0xF7F2EC),
                panel: Color::hex(0xECE7E1),
                elevated: Color::hex(0xFFFDF9),
                hover: Color::hex(0xE2DAD0),
                active: Color::hex(0xE2DAD0),
                border: Color::hex(0xD5CBC1),
                text: Color::hex(0x302720),
                text_secondary: Color::hex(0x62544A),
                text_muted: Color::hex(0x685A50),
                disabled_text: Color::hex(0x685A50),
                accent: Color::hex(0x98623E),
                accent_hover: Color::hex(0x824F30),
                accent_pressed: Color::hex(0x704329),
                accent_text: Color::hex(0xFFFFFF),
                selection: Color::hex(0xEBD3BA),
                cursor: Color::hex(0x98623E),
                line_highlight: Color::hex(0xF0E7DD),
            },
            syntax: SyntaxColors {
                keyword: Color::hex(0x864F2A),
                string: Color::hex(0x91445E),
                comment: Color::hex(0x685A50),
                function: Color::hex(0x2D6283),
                type_name: Color::hex(0x366747),
                number: Color::hex(0x99422B),
                constant: Color::hex(0x7A5712),
                attribute: Color::hex(0x7F5234),
                macro_name: Color::hex(0x7F5234),
                operator: Color::hex(0x62544A),
            },
            status: StatusColors {
                error: Color::hex(0xA8382C),
                warning: Color::hex(0x7F5200),
                success: Color::hex(0x2F6B3F),
                info: Color::hex(0x2A6A8F),
                debug: Color::hex(0x9B4964),
                diff_added_bg: Color::hex(0xD7DCD0),
                diff_removed_bg: Color::hex(0xEAD4CD),
                diff_modified_bg: Color::hex(0xE4D8C6),
            },
            terminal: TerminalColors {
                ansi: [
                    0x302720, 0xA8382C, 0x2F6B3F, 0x8A5A00, 0x326C91, 0x9B4964, 0x1F6B66, 0x75665B,
                    0x62544A, 0xC0473A, 0x386A49, 0x805B13, 0x2A6A8F, 0xB05A78, 0x2C7D77, 0xD0BFB0,
                ]
                .map(Color::hex),
            },
        }
    }

    /// The Obsidian Dark specification, except the comment color
    /// (#A7A8AE -> #ACADB3) so comments stay readable on selected text.
    pub fn obsidian_dark() -> Self {
        Self {
            name: "Obsidian Dark".to_string(),
            ui: UiColors {
                background: Color::hex(0x202124),
                panel: Color::hex(0x303136),
                elevated: Color::hex(0x3A3B41),
                hover: Color::hex(0x414249),
                active: Color::hex(0x414249),
                border: Color::hex(0x494A50),
                text: Color::hex(0xF4F4F5),
                text_secondary: Color::hex(0xC4C4C8),
                text_muted: Color::hex(0xA7A8AE),
                disabled_text: Color::hex(0xB1B1B6),
                accent: Color::hex(0xF2B880),
                accent_hover: Color::hex(0xFFD0A0),
                accent_pressed: Color::hex(0xDFA36D),
                accent_text: Color::hex(0x302216),
                selection: Color::hex(0x494039),
                cursor: Color::hex(0xF2B880),
                line_highlight: Color::hex(0x292A2E),
            },
            syntax: SyntaxColors {
                keyword: Color::hex(0xF2B880),
                string: Color::hex(0xD9A7B7),
                comment: Color::hex(0xACADB3),
                function: Color::hex(0x9FC8E8),
                type_name: Color::hex(0xB6D7BE),
                number: Color::hex(0xE7A18C),
                constant: Color::hex(0xE9CD85),
                attribute: Color::hex(0xD8C08C),
                macro_name: Color::hex(0xD8C08C),
                operator: Color::hex(0xD0D0D4),
            },
            status: StatusColors {
                error: Color::hex(0xFF928E),
                warning: Color::hex(0xF2C477),
                success: Color::hex(0xA8D5A0),
                info: Color::hex(0xA5C9E8),
                debug: Color::hex(0xD0B0E8),
                diff_added_bg: Color::hex(0x293D31),
                diff_removed_bg: Color::hex(0x482D30),
                diff_modified_bg: Color::hex(0x443A29),
            },
            terminal: TerminalColors {
                ansi: [
                    0x303136, 0xFF928E, 0xA8D5A0, 0xF2C477, 0xA5C9E8, 0xD0B0E8, 0x98D6CF, 0xC4C4C8,
                    0xA7A8AE, 0xFFB3B0, 0xC3E6BC, 0xFFDA9C, 0xC4DEF3, 0xE3CBF3, 0xB8E8E2, 0xF4F4F5,
                ]
                .map(Color::hex),
            },
        }
    }

    /// The Obsidian Light specification, with a few colors darkened just
    /// enough to reach 4.5:1 on the surfaces they are drawn over: accent
    /// #A96F35 -> #98612F (white text on it was 4.19:1), text_muted
    /// #66666D -> #65656C, disabled_text #6C6B68 -> #666562, keyword
    /// #865522 -> #845422, number #A74630 -> #9E422D, macro and attribute
    /// #875727 -> #835426, comment #66666D -> #5E5E65.
    pub fn obsidian_light() -> Self {
        Self {
            name: "Obsidian Light".to_string(),
            ui: UiColors {
                background: Color::hex(0xF5F3EF),
                panel: Color::hex(0xE7E3DC),
                elevated: Color::hex(0xFFFDF9),
                hover: Color::hex(0xDDD8D0),
                active: Color::hex(0xDDD8D0),
                border: Color::hex(0xC8C3BA),
                text: Color::hex(0x242424),
                text_secondary: Color::hex(0x505057),
                text_muted: Color::hex(0x65656C),
                disabled_text: Color::hex(0x666562),
                accent: Color::hex(0x98612F),
                accent_hover: Color::hex(0x8F592C),
                accent_pressed: Color::hex(0x754722),
                accent_text: Color::hex(0xFFFFFF),
                selection: Color::hex(0xE8D6C1),
                cursor: Color::hex(0x98612F),
                line_highlight: Color::hex(0xEDEAE4),
            },
            syntax: SyntaxColors {
                keyword: Color::hex(0x845422),
                string: Color::hex(0x91435F),
                comment: Color::hex(0x5E5E65),
                function: Color::hex(0x285F89),
                type_name: Color::hex(0x356747),
                number: Color::hex(0x9E422D),
                constant: Color::hex(0x79550E),
                attribute: Color::hex(0x835426),
                macro_name: Color::hex(0x835426),
                operator: Color::hex(0x505057),
            },
            status: StatusColors {
                error: Color::hex(0xB4232D),
                warning: Color::hex(0x865500),
                success: Color::hex(0x28713D),
                info: Color::hex(0x285F8F),
                debug: Color::hex(0x76509B),
                diff_added_bg: Color::hex(0xDCEBDD),
                diff_removed_bg: Color::hex(0xF5DEDF),
                diff_modified_bg: Color::hex(0xF0E4C9),
            },
            terminal: TerminalColors {
                ansi: [
                    0x242424, 0xB4232D, 0x28713D, 0x865500, 0x285F8F, 0x76509B, 0x1F6E69, 0x65656C,
                    0x505057, 0xC23440, 0x2F7B43, 0x8F5C00, 0x3369A0, 0x8559AC, 0x297A74, 0xC8C3BA,
                ]
                .map(Color::hex),
            },
        }
    }
}
