//! The scope a tool changes (« Portée », OpenCutList's « make unique »): this occurrence, made
//! a part of its own, or every occurrence of its part (docs/model/twins.md). One option, saved
//! under one key, for every tool that has it — each its default, its texts, and whether the
//! other modifier switches it.

use skraft_i18n::t;
use skraft_model::{EntityPath, Scope};

use crate::tools::{Command, Cx, Key, OptionChoice, OptionValue, ToolInput, ToolOption};

/// The option's key, and its values.
pub const SCOPE: &str = "scope";
pub(in crate::tools) const ALL: &str = "all";
const THIS: &str = "this";

/// The scope chosen, `default` when none is.
pub(in crate::tools) fn scope(cx: &Cx<'_>, default: Scope) -> Scope {
    match cx.choice(SCOPE) {
        Some(THIS) => Scope::This,
        Some(ALL) => Scope::All,
        _ => default,
    }
}

/// A tool's words for its scope option.
pub(in crate::tools) struct ScopeTexts {
    pub label: String,
    pub tip: String,
    /// « Toutes les occurrences », maybe with their count.
    pub all: String,
    pub all_tip: String,
    pub this: String,
    pub this_tip: String,
}

/// The option, its default choice first.
pub(in crate::tools) fn scope_option(cx: &Cx<'_>, default: Scope, texts: ScopeTexts) -> ToolOption {
    let value = if scope(cx, default) == Scope::This { THIS } else { ALL };
    let all = OptionChoice { value: ALL, label: texts.all, tip: texts.all_tip, icon: Some("scope_all") };
    let this = OptionChoice { value: THIS, label: texts.this, tip: texts.this_tip, icon: Some("scope_this") };
    let choices = if default == Scope::This { vec![this, all] } else { vec![all, this] };
    ToolOption {
        key: SCOPE,
        label: texts.label,
        tip: texts.tip,
        value: OptionValue::Choice(value.into()),
        choices,
        saved: true,
        icon: None,
        swatch: None,
        enabled: true,
    }
}

/// The other modifier tapped: the scope switched. `None` when the input is not that.
pub(in crate::tools) fn switch_scope(input: &ToolInput, cx: &Cx<'_>, default: Scope) -> Option<Vec<Command>> {
    let ToolInput::Key { key: Key::Alt, .. } = input else { return None };
    let next = if scope(cx, default) == Scope::This { ALL } else { THIS };
    Some(vec![Command::SetOption { key: SCOPE, value: OptionValue::Choice(next.into()) }])
}

/// The scope of a tool that changes parts from outside as in one open: the open part's there
/// (docs/model/opening-a-part.md), else the tool's, every occurrence by default.
pub(in crate::tools) fn part_scope(cx: &Cx<'_>) -> Scope {
    if cx.open_part.is_some() { cx.part_scope } else { scope(cx, Scope::All) }
}

/// Is `aimed` placed once? Its scope says nothing then: both choices are the same
/// (docs/model/data-model.md).
fn placed_once(cx: &Cx<'_>, aimed: &EntityPath) -> bool {
    cx.copies_shown(aimed) <= 1
}

/// The option of a tool changing every occurrence by default, `aimed` the part it would change:
/// `counted` names its occurrences; placed once, the option is greyed, in its place — hidden, the
/// card changed its width at each part the cursor went over.
pub(in crate::tools) fn copies_scope_option(
    cx: &Cx<'_>,
    aimed: Option<&EntityPath>,
    mut texts: ScopeTexts,
    counted: impl FnOnce(usize) -> String,
) -> ToolOption {
    let Some(aimed) = aimed else { return scope_option(cx, Scope::All, texts) };
    if placed_once(cx, aimed) {
        return greyed(scope_option(cx, Scope::All, texts), &t!("tool.boolean.option.scope_once"));
    }
    texts.all = counted(cx.copies_shown(aimed));
    scope_option(cx, Scope::All, texts)
}

/// `option` greyed, its tips saying `why`.
pub(in crate::tools) fn greyed(mut option: ToolOption, why: &str) -> ToolOption {
    option.enabled = false;
    option.tip = why.to_owned();
    for c in &mut option.choices {
        c.tip = why.to_owned();
    }
    option
}

/// The scope option of a tool that changes parts from outside as in one open, `tip` and
/// `this_tip` its words. None in an open part, whose scope is in the context card.
pub(in crate::tools) fn part_scope_option(cx: &Cx<'_>, aimed: Option<&EntityPath>, tip: String, this_tip: String) -> Option<ToolOption> {
    if cx.open_part.is_some() {
        return None;
    }
    let texts = ScopeTexts {
        label: t!("tool.boolean.option.scope"),
        tip,
        all: t!("tool.boolean.option.all"),
        all_tip: t!("tool.boolean.option.all_tip"),
        this: t!("tool.boolean.option.this"),
        this_tip,
    };
    Some(copies_scope_option(cx, aimed, texts, |n| t!("tool.boolean.option.all_count", count = n)))
}

/// The other modifier tapped, out of an open part: such a tool's scope switched, unless the part
/// `aimed` is placed once (its option greyed).
pub(in crate::tools) fn switch_part_scope(
    input: &ToolInput,
    cx: &Cx<'_>,
    aimed: impl FnOnce() -> Option<EntityPath>,
) -> Option<Vec<Command>> {
    if cx.open_part.is_some() {
        return None;
    }
    let switched = switch_scope(input, cx, Scope::All)?;
    aimed().is_none_or(|p| !placed_once(cx, &p)).then_some(switched)
}
