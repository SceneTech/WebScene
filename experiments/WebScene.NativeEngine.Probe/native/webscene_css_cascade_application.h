#pragma once
#include "webscene_css_property_mask.h"
#include "webscene_css_rule_operations.h"
#include <array>
#include <span>

namespace webscene_native::css {
// Custom properties can resolve differently on each matched element. Keep
// var() consumers eligible even when the units occur only in an alias.
inline bool viewport_font_candidate(
    std::string_view name, std::string_view value, bool include_variables = true)
{
    return (name == "font-size" || name == "font")
        && (value.find("vw") != std::string_view::npos
            || value.find("vh") != std::string_view::npos
            || (include_variables && value.find("var(") != std::string_view::npos));
}

// Input rules are already matched and sorted in ascending cascade precedence.
// Preserve runtime ordering: custom properties, ordinary values, dependent inline
// values, then inline transitions. The callback applies one declaration and origin.
template<typename Apply>
void apply_matched_declarations(dom_node& node,const cascaded_rule_order& order,
    Apply&& apply)
{
        // CSS custom properties are cascaded before dependent declarations
        // are computed. Applying each rule eagerly made a base button height
        // resolve before a later size token was available.
        for_each_cascaded_declaration(
            order,
            true,
            [&](const css_declaration& declaration) { apply(declaration, false); });
        for_each_cascaded_declaration(
            order,
            false,
            [&](const css_declaration& declaration) { apply(declaration, false); });
        // An inline declaration can be authored before the stylesheet that
        // defines one of its var() references is connected. Its first
        // computed-value attempt is then invalid, but the authored tokens must
        // remain live and be recomputed when the variable becomes available.
        // Replay variable-dependent inline declarations and explicit dimension
        // inheritance, whose computed values can change with the parent.
        // Temporarily removing the inline guard lets a declaration update its own
        // computed value while the important-origin mask still prevents a
        // normal inline declaration from overriding an author !important rule.
        uint64_t inline_groups = 0U;
        bool ordered_inline_replay =
            node.authored_style().requires_full_replay;
        node.authored_style().for_each_declaration(
            [&](const std::string& name, const std::string&) {
                if (name.starts_with("--")
                    || node.authored_style().important_declarations.contains(name)) {
                    return;
                }
                const auto group = css::property_mask(name);
                ordered_inline_replay = ordered_inline_replay || name == "all"
                    || (group != 0U && (inline_groups & group) != 0U);
                inline_groups |= group;
            });
        const auto author_important_wins = [&](std::string_view inline_name) {
            for (const auto* rule : order.important()) {
                for (const auto& declaration : rule->declarations()) {
                    if (!declaration.important || declaration.name.starts_with("--")) {
                        continue;
                    }
                    auto wins = false;
                    for_each_effective_property_component(
                        declaration.name,
                        declaration.value,
                        [&](std::string_view name, std::string_view) {
                            wins = wins || name == "all" || name == inline_name
                                || (name == "grid-template"
                                    && (inline_name == "grid-template-columns"
                                        || inline_name == "grid-template-rows"));
                        });
                    if (wins) return true;
                }
            }
            return false;
        };
        node.authored_style().for_each_declaration(
            [&](const std::string& name, const std::string& value) {
            const auto inline_important =
                node.authored_style().important_declarations.contains(name);
            const auto inherited_dimension = (name == "width" || name == "height")
                && trim_css_view(value) == "inherit";
            const auto property_mask = css::property_mask(name);
            const auto cold_inline = property_mask == 0U || name == "grid-template";
            if (name.starts_with("--") || inline_important
                || (!ordered_inline_replay
                    && !cold_inline
                    && value.find("var(") == std::string::npos
                    && !viewport_font_candidate(name, value)
                    && !inherited_dimension)
                || (cold_inline && author_important_wins(name))) return;
            const auto retained_inline_mask = node.style.inline_property_mask;
            node.style.inline_property_mask &= ~property_mask;
            apply({name, value, false}, true);
            node.style.inline_property_mask = retained_inline_mask;
            // A normal inline shorthand supplies both axes, except those
            // independently won by an important stylesheet declaration.
            if (name == "grid-template" && !order.important().empty()) {
                for_each_cascaded_declaration(order, false, [&](const css_declaration& winner) {
                    if (winner.important && (winner.name == "grid-template-columns"
                            || winner.name == "grid-template-rows"
                            || winner.name == "grid-template-areas")) {
                        apply(winner, false);
                    }
                });
            }
        });
        // Inline transition declarations are stored separately from the hot
        // style object. Recascade clears cold animation state before applying
        // stylesheet rules, so restore the inline origin afterward while
        // retaining per-longhand !important precedence.
        constexpr std::array transition_properties{
            "transition",
            "transition-property",
            "transition-duration",
            "transition-delay",
            "transition-timing-function"
        };
        for (const auto* property : transition_properties) {
            const auto authored = node.authored_style().declarations.find(property);
            if (authored == node.authored_style().declarations.end()) continue;
            const auto inline_important =
                node.authored_style().important_declarations.contains(property);
            if (inline_important) continue;
            const auto property_mask = css::property_mask(property);
            if ((node.style.important_property_mask & property_mask) != 0U) continue;
            apply({property, authored->second, false},false);
        }
        // Inline !important is the highest author-origin tier. The hot style
        // fields retain ordinary inline declarations between cascades, but an
        // author !important rule is allowed to replace those fields while the
        // rule list is applied. Replaying only the authored important tier
        // restores the CSS cascade order without reapplying every ordinary
        // inline declaration or adding a mutation-lived winner cache.
        node.authored_style().for_each_declaration(
            [&](const std::string& name, const std::string& value) {
            if (name.starts_with("--")
                || !node.authored_style().important_declarations.contains(name)) {
                return;
            }
            const auto property_mask = css::property_mask(name);
            const auto retained_inline_mask = node.style.inline_property_mask;
            node.style.inline_property_mask &= ~property_mask;
            apply({name, value, true}, true);
            node.style.inline_property_mask = retained_inline_mask;
        });
        // The native checkbox and radio widgets have no author-sizable
        // padding or border. Broad input rules must not enlarge the glyph.
        if (node.tag == "input") {
            const auto type = node.attributes.find("type");
            if (type != node.attributes.end() && (type->second == "checkbox" || type->second == "radio")) {
                auto& style = node.style;
                style.padding_left = style.padding_right = style.padding_top = style.padding_bottom = {};
                style.border_left_width = style.border_right_width = {};
                style.border_top_width = style.border_bottom_width = {};
            }
        }
}

template<typename Apply>
void apply_matched_declarations(dom_node& node,std::span<const css_rule* const> matched_rules,
    Apply&& apply)
{
        const cascaded_rule_order order(matched_rules);
        apply_matched_declarations(node,order,std::forward<Apply>(apply));
}
} // namespace webscene_native::css
