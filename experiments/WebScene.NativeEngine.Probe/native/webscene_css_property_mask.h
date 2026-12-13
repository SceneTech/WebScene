#pragma once
#include "webscene_css_box_values.h"
#include <limits>

namespace webscene_native::css {
// Existing native style storage groups used for inline/important precedence.
// These masks describe modeled fields, not a full CSS property registry.
enum inline_style_property : uint64_t {
    inline_width = 1ULL << 0U,
    inline_height = 1U << 1U,
    inline_left = 1U << 2U,
    inline_top = 1U << 3U,
    inline_right = 1U << 4U,
    inline_bottom = 1U << 5U,
    inline_display = 1U << 6U,
    inline_position = 1U << 7U,
    inline_flex_direction = 1U << 8U,
    inline_flex_grow = 1U << 9U,
    inline_background = 1U << 10U,
    inline_overflow = 1U << 11U,
    inline_color = 1U << 12U,
    inline_font_size = 1U << 13U,
    inline_font_family = 1U << 14U,
    inline_font_weight = 1U << 15U,
    inline_line_height = 1U << 16U,
    inline_text_align = 1U << 17U,
    inline_visibility = 1U << 18U,
    inline_pointer_events = 1U << 19U,
    inline_padding = 1U << 20U,
    inline_margin = 1U << 21U,
    inline_align_items = 1U << 22U,
    inline_opacity = 1U << 23U,
    inline_flex_wrap = 1U << 24U,
    inline_flex_shrink = 1U << 25U,
    inline_align_self = 1U << 26U,
    inline_min_width = 1U << 27U,
    inline_justify_content = 1U << 28U,
    inline_box_sizing = 1U << 29U,
    inline_border_radius = 1U << 30U,
    inline_transform = 1ULL << 31U,
    inline_white_space = 1ULL << 32U,
    inline_min_height = 1ULL << 33U,
    inline_max_width = 1ULL << 34U,
    inline_max_height = 1ULL << 35U,
    inline_gap = 1ULL << 36U,
    inline_box_shadow = 1ULL << 37U,
    inline_transform_origin = 1ULL << 38U,
    inline_svg_fill = 1ULL << 39U,
    inline_svg_stroke = 1ULL << 40U,
    inline_cursor = 1ULL << 41U,
    inline_letter_spacing = 1ULL << 42U,
    inline_word_spacing = 1ULL << 43U,
    inline_z_index = 1ULL << 44U,
    inline_float = 1ULL << 45U,
    inline_border = 1ULL << 46U,
    inline_flex_basis = 1ULL << 47U,
    inline_grid = 1ULL << 48U,
    inline_transition_property = 1ULL << 49U,
    inline_transition_duration = 1ULL << 50U,
    inline_transition_delay = 1ULL << 51U,
    inline_transition_timing = 1ULL << 52U,
    inline_table_border_model = 1ULL << 53U,
    inline_font_smoothing = 1ULL << 54U,
    inline_background_image = 1ULL << 55U,
    inline_contain = 1ULL << 56U,
    inline_svg_text_anchor = 1ULL << 57U,
    inline_scrollbar_width = 1ULL << 58U,
    inline_scrollbar_color = 1ULL << 59U,
    inline_svg_stroke_width = 1ULL << 60U,
    inline_align_content = 1ULL << 61U,
    inline_accessibility_colors = 1ULL << 62U,
    inline_containment_features = 1ULL << 63U,
    inline_transition = inline_transition_property | inline_transition_duration
        | inline_transition_delay | inline_transition_timing
};

struct effective_property_metadata final {
    std::string_view name;
    uint64_t mask;
    std::array<std::string_view, 4> longhands;
    uint8_t longhand_count;
    bool apply_expansion;
};

#include "generated/webscene_css_property_metadata.inc"

inline const effective_property_metadata* find_effective_property_metadata(
    std::string_view name)
{
    size_t first = 0U;
    size_t count = effective_property_metadata_catalog.size();
    while (count != 0U) {
        const auto step = count / 2U;
        const auto index = first + step;
        if (effective_property_metadata_catalog[index].name < name) {
            first = index + 1U;
            count -= step + 1U;
        } else {
            count = step;
        }
    }
    if (first == effective_property_metadata_catalog.size()
        || effective_property_metadata_catalog[first].name != name) {
        return nullptr;
    }
    return &effective_property_metadata_catalog[first];
}

template<typename Apply>
bool for_each_effective_property_component(
    std::string_view name,
    std::string_view value,
    Apply&& apply)
{
    const auto* metadata = find_effective_property_metadata(name);
    if (metadata == nullptr || metadata->longhand_count == 0U) {
        apply(name, value);
        return false;
    }
    if (metadata->longhand_count == 1U) {
        apply(metadata->longhands[0], value);
        return true;
    }
    std::array<std::string_view, 4> values{};
    size_t value_count = 0U;
    size_t start = std::string_view::npos;
    int depth = 0;
    for (size_t index = 0; index <= value.size(); ++index) {
        const auto character = index < value.size() ? value[index] : ' ';
        if (character == '(') ++depth;
        else if (character == ')' && depth > 0) --depth;
        if (std::isspace(static_cast<unsigned char>(character)) && depth == 0) {
            if (start == std::string_view::npos) continue;
            if (value_count == values.size()) {
                apply(name, value);
                return false;
            }
            values[value_count++] = value.substr(start, index - start);
            start = std::string_view::npos;
        } else if (start == std::string_view::npos) {
            start = index;
        }
    }
    if (value_count == 0U || value_count > metadata->longhand_count) {
        apply(name, value);
        return false;
    }
    if (metadata->longhand_count == 2U) {
        apply(metadata->longhands[0], values[0]);
        apply(metadata->longhands[1], value_count > 1U ? values[1] : values[0]);
        return true;
    }
    apply(metadata->longhands[0], values[0]);
    apply(metadata->longhands[1], value_count > 1U ? values[1] : values[0]);
    apply(metadata->longhands[2], value_count > 2U ? values[2] : values[0]);
    apply(metadata->longhands[3], value_count > 3U ? values[3]
        : value_count > 1U ? values[1] : values[0]);
    return true;
}

inline uint64_t property_mask(std::string_view name)
    {
        if (name == "all") return std::numeric_limits<uint64_t>::max();
        if (name == "stroke-width") return inline_svg_stroke_width;
        if (name == "scrollbar-width") return inline_scrollbar_width;
        if (name == "scrollbar-color") return inline_scrollbar_color;
        if (name == "width" || name == "inline-size") return inline_width;
        if (name == "height" || name == "block-size") return inline_height;
        if (name == "min-width" || name == "min-inline-size") return inline_min_width;
        if (name == "min-height" || name == "min-block-size") return inline_min_height;
        if (name == "max-width" || name == "max-inline-size") return inline_max_width;
        if (name == "max-height" || name == "max-block-size") return inline_max_height;
        if (name == "display") return inline_display;
        if (name == "position") return inline_position;
        if (name == "contain") return inline_contain;
        if (name == "container-type" || name == "container-name"
            || name == "container" || name == "content-visibility"
            || name == "contain-intrinsic-size") return inline_containment_features;
        if (name == "float" || name == "cssFloat") return inline_float;
        if (name == "z-index" || name == "zIndex") return inline_z_index;
        if (name == "flex-direction" || name == "flexDirection") {
            return inline_flex_direction;
        }
        if (name == "flex-flow" || name == "flexFlow") {
            return inline_flex_direction | inline_flex_wrap;
        }
        if (name == "flex") {
            return inline_flex_grow | inline_flex_shrink | inline_flex_basis;
        }
        if (name == "flex-grow") return inline_flex_grow;
        if (name == "flex-shrink") return inline_flex_shrink;
        if (name == "flex-basis") return inline_flex_basis;
        if (name == "flex-wrap" || name == "flexWrap") return inline_flex_wrap;
        // Track longhands use the per-property cascade replay path. Sharing
        // inline_grid would freeze stylesheet rows after a column write and
        // retain stale tracks when removing just one axis through CSSOM.
        if (name == "grid-template"
            || name == "grid-template-areas"
            || name == "grid-area" || name == "grid-row"
            || name == "grid-row-start" || name == "grid-row-end"
            || name == "grid-column" || name == "grid-column-start"
            || name == "grid-column-end") {
            return inline_grid;
        }
        if (name == "transition") return inline_transition;
        if (name == "transition-property") return inline_transition_property;
        if (name == "transition-duration") return inline_transition_duration;
        if (name == "transition-delay") return inline_transition_delay;
        if (name == "transition-timing-function") return inline_transition_timing;
        if (name == "transition-behavior") return inline_transition_property;
        if (name == "background") return inline_background | inline_background_image;
        if (name == "background-color" || name == "backgroundColor") {
            return inline_background;
        }
        if (name == "background-image" || name == "backgroundImage") {
            return inline_background_image;
        }
        if (name == "visibility") return inline_visibility;
        if (name == "pointer-events") return inline_pointer_events;
        if (name == "color") return inline_color;
        if (name == "color-scheme" || name == "accent-color") {
            return inline_accessibility_colors;
        }
        if (name == "fill") return inline_svg_fill;
        if (name == "stroke") return inline_svg_stroke;
        if (name == "text-anchor") return inline_svg_text_anchor;
        if (name == "cursor") return inline_cursor;
        if (name == "font-size") return inline_font_size;
        if (name == "font-family") return inline_font_family;
        if (name == "-webkit-font-smoothing" || name == "webkit-font-smoothing"
            || name == "webkitFontSmoothing") {
            return inline_font_smoothing;
        }
        if (name == "font-weight") return inline_font_weight;
        if (name == "line-height") return inline_line_height;
        if (name == "letter-spacing") return inline_letter_spacing;
        if (name == "word-spacing") return inline_word_spacing;
        if (name == "text-align") return inline_text_align;
        if (name == "white-space") return inline_white_space;
        const auto direct_metadata = find_effective_property_metadata(name);
        if (direct_metadata != nullptr) return direct_metadata->mask;
        std::string canonical_storage;
        auto canonical_name = name;
        const auto needs_canonical_name = name == "grid-gap"
            || name == "grid-row-gap" || name == "grid-column-gap"
            || std::any_of(name.begin(), name.end(), [](unsigned char character) {
                return std::isupper(character) != 0;
            });
        if (needs_canonical_name) {
            canonical_storage = canonical_property_name(name);
            canonical_name = canonical_storage;
            const auto canonical_metadata =
                find_effective_property_metadata(canonical_name);
            if (canonical_metadata != nullptr) return canonical_metadata->mask;
        }
        if (name == "align-items") return inline_align_items;
        if (name == "align-self") return inline_align_self;
        if (name == "align-content" || name == "alignContent") return inline_align_content;
        if (name == "justify-content") return inline_justify_content;
        if (name == "border-spacing" || name == "borderSpacing"
            || name == "border-collapse" || name == "borderCollapse") {
            return inline_table_border_model;
        }
        if (name == "box-sizing") return inline_box_sizing;
        if (name == "box-shadow" || name == "boxShadow") return inline_box_shadow;
        if (canonical_name == "border"
            || canonical_name == "border-style"
            || (canonical_name.starts_with("border-")
                && canonical_name.ends_with("-style"))
            || canonical_name == "border-top"
            || canonical_name == "border-right"
            || canonical_name == "border-bottom"
            || canonical_name == "border-left") {
            return inline_border;
        }
        if (name == "border-radius"
            || name == "border-top-left-radius" || name == "border-top-right-radius"
            || name == "border-bottom-right-radius" || name == "border-bottom-left-radius"
            || name == "border-start-start-radius" || name == "border-start-end-radius"
            || name == "border-end-end-radius" || name == "border-end-start-radius") {
            return inline_border_radius;
        }
        if (name == "transform") return inline_transform;
        if (name == "transform-origin" || name == "transformOrigin") {
            return inline_transform_origin;
        }
        if (name == "opacity") return inline_opacity;
        return 0U;
    }

} // namespace webscene_native::css
