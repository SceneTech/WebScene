#pragma once

#include "webscene_native_engine.h"
#include "webscene_named_colors.h"
#include "webscene_accessibility_preferences.h"
#include "graphics/canvas_backing.h"
#include "graphics/image_lease_abi.h"

#include <algorithm>
#include <array>
#include <cctype>
#include <cstdint>
#include <functional>
#include <limits>
#include <memory>
#include <memory_resource>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace webscene_native {

enum class length_unit : uint8_t {
    automatic,
    pixels,
    percent,
    em,
    rem,
    viewport_width,
    viewport_height,
    viewport_width_capped,
    viewport_height_capped,
    viewport_width_floored,
    viewport_height_floored,
    container_inline,
    container_block,
    container_min,
    container_max,
    max_content,
    min_content,
    fit_content,
    stretch
};

struct css_length final {
    float value{0};
    length_unit unit{length_unit::automatic};
    // CSS calc() can combine a percentage with an absolute offset, for example
    // calc(50% - 32px). Keep both terms until the containing size is known.
    float pixel_offset{0};
};

struct retained_filter_function final {
    uint32_t flags{0};
    float amount{0};

    bool operator==(const retained_filter_function&) const = default;
};

inline float retained_filter_identity_amount(uint32_t flags) noexcept
{
    return flags == (1U << 31U) || flags == (1U << 29U)
        || flags == (1U << 27U) ? 1.0F : 0.0F;
}

inline bool make_retained_filter_lists_compatible(
    std::vector<retained_filter_function>& left,
    std::vector<retained_filter_function>& right)
{
    const auto shared = std::min(left.size(), right.size());
    for (size_t index = 0U; index < shared; ++index) {
        if (left[index].flags != right[index].flags) return false;
    }
    if (left.size() > right.size()) {
        for (size_t index = right.size(); index < left.size(); ++index) {
            right.push_back({
                left[index].flags,
                retained_filter_identity_amount(left[index].flags)});
        }
    } else if (right.size() > left.size()) {
        for (size_t index = left.size(); index < right.size(); ++index) {
            left.push_back({
                right[index].flags,
                retained_filter_identity_amount(right[index].flags)});
        }
    }
    return true;
}

struct layout_rect final {
    float x{0};
    float y{0};
    float width{0};
    float height{0};
};

enum class display_mode : uint8_t {
    block,
    flex,
    inline_flow,
    inline_block,
    inline_flex,
    grid,
    inline_grid,
    table,
    inline_table,
    table_row_group,
    table_header_group,
    table_footer_group,
    table_row,
    table_cell,
    table_column_group,
    table_column,
    table_caption,
    list_item,
    contents,
    none
};

enum class position_mode : uint8_t {
    normal,
    relative,
    absolute,
    fixed,
    sticky
};

enum class flex_direction : uint8_t {
    row,
    column
};

enum class align_mode : uint8_t {
    stretch,
    start,
    center,
    end,
    baseline
};

enum class justify_mode : uint8_t {
    start,
    center,
    end,
    space_between,
    space_around,
    space_evenly
};

enum class overflow_mode : uint8_t {
    visible,
    hidden,
    clip,
    automatic,
    scroll
};

enum class overscroll_behavior : uint8_t {
    automatic,
    contain,
    none
};

enum class touch_action : uint8_t {
    automatic,
    none,
    manipulation,
    pan_x,
    pan_y,
    pan_x_y
};

enum class float_mode : uint8_t {
    none,
    left,
    right
};

struct node_style final {
    struct opacity_keyframe final {
        float offset{0};
        float opacity{1};
    };
    struct rotation_keyframe final {
        float offset{0};
        float degrees{0};
    };
    struct translation_keyframe final {
        float offset{0};
        css_length x{};
        css_length y{};
    };
    struct scale_keyframe final {
        float offset{0};
        float x{1};
        float y{1};
    };
    struct filter_keyframe final {
        float offset{0};
        std::string value;
    };
    struct custom_property_keyframe final {
        float offset{0};
        float value{0};
    };
    struct custom_property_animation final {
        std::string name;
        std::string unit;
        std::vector<custom_property_keyframe> keyframes;
    };

    struct transition_timing final {
        enum class function_kind : uint8_t { cubic_bezier, steps };
        enum class step_position : uint8_t {
            jump_end,
            jump_start,
            jump_none,
            jump_both
        };

        float duration_ms{0};
        float delay_ms{0};
        float x1{0.25F};
        float y1{0.1F};
        float x2{0.25F};
        float y2{1.0F};
        uint32_t step_count{1U};
        function_kind kind{function_kind::cubic_bezier};
        step_position steps_position{step_position::jump_end};
    };

    struct animation_data final {
        static constexpr size_t max_keyframe_animation_tracks = 8U;
        enum class direction_kind : uint8_t {
            normal,
            reverse,
            alternate,
            alternate_reverse
        };
        enum class fill_kind : uint8_t {
            none,
            forwards,
            backwards,
            both
        };
        enum class play_kind : uint8_t {
            running,
            paused
        };
        std::string transition_property_value{"all"};
        std::string transition_duration_value{"0s"};
        std::string transition_delay_value{"0s"};
        std::string transition_timing_function_value{"ease"};
        std::string transition_behavior_value{"normal"};
        transition_timing transform_transition{};
        transition_timing left_transition{};
        transition_timing top_transition{};
        transition_timing opacity_transition{};
        transition_timing color_transition{};
        transition_timing background_color_transition{};
        transition_timing filter_transition{};
        transition_timing display_transition{};
        transition_timing block_size_transition{};
        transition_timing content_visibility_transition{};
        bool display_transition_allow_discrete{false};
        bool content_visibility_transition_allow_discrete{false};
        std::string animation_name_value{"none"};
        std::string animation_duration_value{"0s"};
        std::string animation_delay_value{"0s"};
        std::string animation_timing_function_value{"ease"};
        std::string animation_iteration_count_value{"1"};
        std::string animation_direction_value{"normal"};
        std::string animation_fill_mode_value{"none"};
        std::string animation_play_state_value{"running"};
        struct keyframe_animation final {
            std::string name;
            std::string signature;
            std::vector<opacity_keyframe> opacity_keyframes;
            std::vector<translation_keyframe> translation_keyframes;
            std::vector<scale_keyframe> scale_keyframes;
            std::vector<rotation_keyframe> rotation_keyframes;
            std::vector<filter_keyframe> filter_keyframes;
            std::vector<custom_property_animation> custom_property_animations;
            float duration_ms{0};
            float delay_ms{0};
            float iterations{1};
            direction_kind direction{direction_kind::normal};
            fill_kind fill_mode{fill_kind::none};
            play_kind play_state{play_kind::running};
            float x1{0.25F};
            float y1{0.1F};
            float x2{0.25F};
            float y2{1.0F};
            uint32_t step_count{1U};
            transition_timing::function_kind timing_kind{
                transition_timing::function_kind::cubic_bezier};
            transition_timing::step_position step_position{
                transition_timing::step_position::jump_end};
        };
        std::vector<keyframe_animation> keyframe_animations;
    };

    const animation_data& animations() const noexcept
    {
        static const animation_data defaults;
        return animation_state == nullptr ? defaults : *animation_state;
    }

    bool has_animation_data() const noexcept
    {
        return animation_state != nullptr;
    }

    const animation_data* animation_data_identity() const noexcept
    {
        return animation_state.get();
    }

    animation_data& mutable_animations()
    {
        if (animation_state == nullptr) {
            animation_state = std::make_shared<animation_data>();
        } else if (animation_state.use_count() != 1) {
            animation_state = std::make_shared<animation_data>(*animation_state);
        }
        return *animation_state;
    }

    void clear_animations() noexcept
    {
        animation_state.reset();
    }

    struct custom_property_data final {
        std::unordered_map<std::string, std::string> values;
        std::unordered_set<std::string> important;
        std::unordered_map<std::string, std::string> dependent_values;
    };

    const custom_property_data& custom_properties() const noexcept
    {
        static const custom_property_data empty;
        return custom_property_state == nullptr ? empty : *custom_property_state;
    }

    custom_property_data& mutable_custom_properties()
    {
        if (custom_property_state == nullptr) {
            custom_property_state = std::make_shared<custom_property_data>();
        } else if (custom_property_state.use_count() != 1) {
            custom_property_state =
                std::make_shared<custom_property_data>(*custom_property_state);
        }
        return *custom_property_state;
    }

    bool has_custom_properties() const noexcept
    {
        return custom_property_state != nullptr
            && (!custom_property_state->values.empty()
                || !custom_property_state->important.empty()
                || !custom_property_state->dependent_values.empty());
    }

    const custom_property_data* custom_property_data_identity() const noexcept
    {
        return custom_property_state.get();
    }

    void clear_custom_properties() noexcept
    {
        custom_property_state.reset();
    }

    void move_custom_properties_from(node_style& source) noexcept
    {
        custom_property_state = std::move(source.custom_property_state);
    }

    struct background_image_data final {
        float linear_angle{180};
        std::vector<uint32_t> linear_colors;
        std::string image_value{"none"};
        std::string image_markup;
        std::string image_view_box;
        std::string repeat{"repeat"};
        std::string position_x{"0%"};
        std::string position_y{"0%"};
        std::string position_value{"0% 0%"};
        std::string size_x{"auto"};
        std::string size_y{"auto"};
        std::string size_value{"auto"};
    };

    const background_image_data& background_image() const noexcept
    {
        static const background_image_data defaults;
        return background_image_state == nullptr
            ? defaults
            : *background_image_state;
    }

    background_image_data& mutable_background_image()
    {
        if (background_image_state == nullptr) {
            background_image_state = std::make_shared<background_image_data>();
        } else if (background_image_state.use_count() != 1) {
            background_image_state =
                std::make_shared<background_image_data>(*background_image_state);
        }
        return *background_image_state;
    }

    bool has_background_image_data() const noexcept
    {
        return background_image_state != nullptr;
    }

    const background_image_data* background_image_data_identity() const noexcept
    {
        return background_image_state.get();
    }

    void clear_background_image() noexcept
    {
        background_image_state.reset();
    }

    struct grid_data final {
        struct track final {
            enum class sizing : uint8_t {
                fixed,
                automatic,
                min_content,
                fractional,
                minmax
            };

            css_length minimum{};
            css_length maximum{};
            float fraction{0};
            sizing kind{sizing::automatic};
            bool maximum_is_auto{false};
        };

        struct named_area final {
            std::string name;
            size_t row_start{0};
            size_t row_end{0};
            size_t column_start{0};
            size_t column_end{0};
        };

        std::vector<track> template_columns;
        std::vector<track> template_rows;
        std::vector<track> auto_columns;
        std::vector<named_area> template_areas;
        size_t template_area_row_count{0};
        size_t template_area_column_count{0};
        bool subgrid_columns{false};
        bool two_columns{false};
        bool auto_flow_column{false};
        bool fractional_rows{false};
        bool span_all{false};
        bool compiled_full_columns{false};
        bool auto_repeat_columns{false};
        int32_t column_start{0};
        std::string template_areas_value{"none"};
        std::string area_value{"auto"};
        std::string row_value{"auto"};
        std::string row_start_value{"auto"};
        std::string row_end_value{"auto"};
        std::string column_value{"auto"};
        std::string column_start_value{"auto"};
        std::string column_end_value{"auto"};
    };

    const grid_data& grid() const noexcept
    {
        static const grid_data defaults;
        return grid_state == nullptr ? defaults : *grid_state;
    }

    grid_data& mutable_grid()
    {
        if (grid_state == nullptr) {
            grid_state = std::make_shared<grid_data>();
        } else if (grid_state.use_count() != 1) {
            grid_state = std::make_shared<grid_data>(*grid_state);
        }
        return *grid_state;
    }

    bool has_grid_data() const noexcept
    {
        return grid_state != nullptr;
    }

    const grid_data* grid_data_identity() const noexcept
    {
        return grid_state.get();
    }

    void clear_grid() noexcept
    {
        grid_state.reset();
    }

    struct pseudo_element final {
        css_length width{};
        css_length height{};
        css_length left{};
        css_length top{};
        css_length right{};
        css_length bottom{};
        css_length padding_left{};
        css_length padding_top{};
        css_length padding_right{};
        css_length padding_bottom{};
        css_length margin_left{};
        css_length margin_top{};
        css_length margin_right{};
        css_length margin_bottom{};
        css_length border_left_width{};
        css_length border_top_width{};
        css_length border_right_width{};
        css_length border_bottom_width{};
        css_length border_top_left_radius{};
        css_length border_top_right_radius{};
        css_length border_bottom_right_radius{};
        css_length border_bottom_left_radius{};
        css_length border_top_left_radius_y{};
        css_length border_top_right_radius_y{};
        css_length border_bottom_right_radius_y{};
        css_length border_bottom_left_radius_y{};
        css_length outline_width{};
        layout_rect layout{};
        float aspect_ratio_width{0};
        float aspect_ratio_height{0};
        display_mode display{display_mode::inline_flow};
        position_mode position{position_mode::normal};
        align_mode align_self{align_mode::stretch};
        int32_t z_index{0};
        float font_size{-1};
        // -1: inherit, -2: normal, <= -3: unitless multiplier encoded as -3 - n.
        float line_height{-1};
        float opacity{1};
        uint32_t background_rgba{0};
        background_image_data background_image{};
        uint32_t foreground_rgba{0};
        uint32_t border_left_rgba{0};
        uint32_t border_top_rgba{0};
        uint32_t border_right_rgba{0};
        uint32_t border_bottom_rgba{0};
        uint32_t outline_rgba{0};
        bool background_current_color{false};
        bool border_left_current_color{true};
        bool border_top_current_color{true};
        bool border_right_current_color{true};
        bool border_bottom_current_color{true};
        // Empty inherits the originating element's computed family. Generated
        // icon glyphs commonly override this independently of their host.
        std::string font_family;
        bool font_family_important{false};
        std::string content;
        std::unordered_map<std::string, std::string> variable_dependent_values;
        bool generated{false};
        bool display_none{false};
        bool visibility_hidden{false};
        bool align_self_specified{false};
        bool border_box{false};
        bool elliptical_border_radius{false};

        const animation_data& animations() const noexcept
        {
            static const animation_data defaults;
            return animation_state == nullptr ? defaults : *animation_state;
        }

        animation_data& mutable_animations()
        {
            if (animation_state == nullptr) {
                animation_state = std::make_shared<animation_data>();
            } else if (animation_state.use_count() != 1) {
                animation_state = std::make_shared<animation_data>(*animation_state);
            }
            return *animation_state;
        }

        bool has_animation_data() const noexcept
        {
            return animation_state != nullptr;
        }

        const animation_data* animation_data_identity() const noexcept
        {
            return animation_state.get();
        }

    private:
        std::shared_ptr<animation_data> animation_state;
    };

    struct pseudo_element_pair final {
        struct placeholder_element final {
            uint32_t foreground_rgba{0};
            float opacity{1};
            bool foreground_specified{false};
        };

        struct details_content_element final {
            css_length margin_inline_start{};
            css_length padding_inline_start{};
            css_length border_inline_start_width{};
            layout_rect layout{};
            float opacity{1};
            animation_data transitions{};
            uint32_t border_inline_start_rgba{0};
            std::string border_image_value;
            bool present{false};
            bool block_size_zero{false};
            bool overflow_hidden{false};
            bool border_inline_start_current_color{true};
        };

        pseudo_element before;
        pseudo_element after;
        placeholder_element placeholder;
        details_content_element details_content;
        bool details_marker_hidden{false};
    };

    const pseudo_element& before_pseudo() const noexcept
    {
        static const pseudo_element empty;
        return pseudo_elements == nullptr ? empty : pseudo_elements->before;
    }

    const pseudo_element& after_pseudo() const noexcept
    {
        static const pseudo_element empty;
        return pseudo_elements == nullptr ? empty : pseudo_elements->after;
    }

    pseudo_element& mutable_before_pseudo()
    {
        ensure_unique_pseudo_elements();
        return pseudo_elements->before;
    }

    pseudo_element& mutable_after_pseudo()
    {
        ensure_unique_pseudo_elements();
        return pseudo_elements->after;
    }

    const pseudo_element_pair::placeholder_element& placeholder_pseudo() const noexcept
    {
        static const pseudo_element_pair::placeholder_element empty;
        return pseudo_elements == nullptr ? empty : pseudo_elements->placeholder;
    }

    pseudo_element_pair::placeholder_element& mutable_placeholder_pseudo()
    {
        ensure_unique_pseudo_elements();
        return pseudo_elements->placeholder;
    }

    const pseudo_element_pair::details_content_element& details_content_pseudo() const noexcept
    {
        static const pseudo_element_pair::details_content_element empty;
        return pseudo_elements == nullptr ? empty : pseudo_elements->details_content;
    }

    pseudo_element_pair::details_content_element& mutable_details_content_pseudo()
    {
        ensure_unique_pseudo_elements();
        return pseudo_elements->details_content;
    }

    bool details_marker_hidden() const noexcept
    {
        return pseudo_elements != nullptr && pseudo_elements->details_marker_hidden;
    }

    bool& mutable_details_marker_hidden()
    {
        ensure_unique_pseudo_elements();
        return pseudo_elements->details_marker_hidden;
    }

    void clear_pseudo_elements() noexcept
    {
        pseudo_elements.reset();
    }

    void move_pseudo_elements_from(node_style& source) noexcept
    {
        pseudo_elements = std::move(source.pseudo_elements);
    }

    bool has_pseudo_elements() const noexcept
    {
        return pseudo_elements != nullptr;
    }

    css_length width{};
    css_length height{};
    css_length min_width{};
    css_length min_height{};
    css_length max_width{};
    css_length max_height{};
    css_length left{};
    css_length top{};
    css_length right{};
    css_length bottom{};
    css_length padding_left{};
    css_length padding_top{};
    css_length padding_right{};
    css_length padding_bottom{};
    css_length margin_left{};
    css_length margin_top{};
    css_length margin_right{};
    css_length margin_bottom{};
    css_length row_gap{};
    css_length column_gap{};
    css_length border_left_width{};
    css_length border_top_width{};
    css_length border_right_width{};
    css_length border_bottom_width{};
    css_length outline_width{};
    css_length outline_offset{};
    css_length border_top_left_radius{};
    css_length border_top_right_radius{};
    css_length border_bottom_right_radius{};
    css_length border_bottom_left_radius{};
    css_length transform_translate_x{};
    css_length transform_translate_y{};
    css_length transform_origin_x{50, length_unit::percent};
    css_length transform_origin_y{50, length_unit::percent};
    float transform_scale_x{1};
    float transform_scale_y{1};
    float transform_rotate_degrees{0};
    float flex_grow{0};
    float flex_shrink{1};
    float aspect_ratio_width{0};
    float aspect_ratio_height{0};
    css_length flex_basis{};
    float opacity{1};
    uint32_t background_rgba{0};
    uint32_t foreground_rgba{0};
    uint32_t border_left_rgba{0};
    uint32_t border_top_rgba{0};
    uint32_t border_right_rgba{0};
    uint32_t border_bottom_rgba{0};
    uint32_t outline_rgba{0};
    float box_shadow_offset_x{0};
    float box_shadow_offset_y{0};
    float box_shadow_blur_radius{0};
    float box_shadow_spread_radius{0};
    uint32_t box_shadow_rgba{0};
    // Negative means unspecified/inherited. Zero is a valid CSS value and is
    // used by visually hidden accessibility content.
    float font_size{-1};
    // -1: inherit, -2: normal, <= -3: unitless multiplier encoded as -3 - n.
    float line_height{-1};
    int32_t font_weight{0};
    float letter_spacing{0};
    float word_spacing{0};
    int32_t z_index{0};
    struct table_style_data final {
        css_length border_spacing_horizontal{2, length_unit::pixels};
        css_length border_spacing_vertical{2, length_unit::pixels};
        bool border_collapsed{false};
    };

    struct textual_style_data final {
        struct scrollbar_style_data final {
            float width{6};
            float height{6};
            float overlay_inset{2};
            float thumb_border_width{0};
            float thumb_min_height{18};
            float thumb_radius{3};
            float track_radius{3};
            uint32_t thumb_rgba{0xA0A0A0D0U};
            uint32_t track_rgba{0x7F7F7F40U};
        } scrollbar;
        std::string font_family;
        // Non-standard but widely deployed on macOS. Keep the authored token
        // so inherited text runs can select the browser-compatible glyph
        // edging mode without making it part of the hot style record.
        std::string font_smoothing;
        std::string text_align;
        std::string vertical_align;
        std::string text_transform;
        std::string white_space;
        // CSS Text Level 4 wrap mode is inherited independently from the
        // white-space shorthand. Empty means inherit; root resolves to wrap.
        std::string text_wrap;
        // Inherited line-breaking policy. Empty values inherit without adding
        // state to descendants; the root resolves both properties to normal.
        std::string word_break;
        std::string overflow_wrap;
        // Replaced-image paint is cold. Empty values represent the initial
        // `fill` and `50% 50%` values without enlarging the hot node record.
        std::string object_fit;
        std::string object_position;
        // Empty is `auto`; used-value resolution walks ancestors only during
        // the uncommon native text-selection default action.
        std::string user_select;
        // Retain only authored hints. The hot record stores the derived
        // stacking-context decision used by every paint/hit traversal.
        std::string will_change;
        // Scroll-chain policy is consulted only while a wheel default action
        // walks exhausted scroll containers, so keep both axes in cold style.
        overscroll_behavior overscroll_x{overscroll_behavior::automatic};
        overscroll_behavior overscroll_y{overscroll_behavior::automatic};
        // Native gesture admission is consulted only for active touch/pen
        // contacts, so keep the non-inherited policy in cold style storage.
        touch_action touch_action_value{touch_action::automatic};
        std::string contain_value;
        std::string container_type{"normal"};
        std::string container_name{"none"};
        std::string content_visibility{"visible"};
        css_length contain_intrinsic_size{};
        // Empty means inherit; computed CSSOM supplies the initial root value.
        std::string color_scheme;
        std::string accent_color;
        // Syntax/computed-value state for retained-scene effects. Paint support
        // is qualified independently; keeping the tokens here avoids enlarging
        // the hot style record for every node.
        std::unordered_map<std::string, std::string> effect_values;
        // Authored cursor token. Cursor is inherited, so an empty value means
        // the host projection resolves the nearest declaration or `auto`.
        std::string cursor;
        // SVG paint values remain tokens so currentColor can resolve against
        // the live inherited foreground when the scene is serialized.
        std::string svg_fill;
        std::string svg_stroke;
        std::string svg_stroke_width;
        std::string svg_text_anchor;
        std::string list_style_position;
        std::string list_style_type;
        // Vertical corner radii are cold: circular radii use the four hot
        // horizontal values above. Elliptical declarations pay for this state
        // through the already-indirected extended style block.
        css_length border_top_left_radius_y{};
        css_length border_top_right_radius_y{};
        css_length border_bottom_right_radius_y{};
        css_length border_bottom_left_radius_y{};
        bool elliptical_border_radius{false};
        table_style_data table;
    };

    const table_style_data& table() const noexcept
    {
        static const table_style_data defaults;
        return textual_state == nullptr ? defaults : textual_state->table;
    }

    table_style_data& mutable_table()
    {
        return mutable_textual().table;
    }

    void clear_table()
    {
        if (textual_state != nullptr) mutable_textual().table = {};
    }

    const textual_style_data& textual() const noexcept
    {
        static const textual_style_data empty;
        return textual_state == nullptr ? empty : *textual_state;
    }

    textual_style_data& mutable_textual()
    {
        if (textual_state == nullptr) {
            textual_state = std::make_shared<textual_style_data>();
        } else if (textual_state.use_count() != 1) {
            textual_state =
                std::make_shared<textual_style_data>(*textual_state);
        }
        return *textual_state;
    }

    const textual_style_data::scrollbar_style_data& scrollbar() const noexcept
    {
        static const textual_style_data::scrollbar_style_data defaults;
        return textual_state == nullptr ? defaults : textual_state->scrollbar;
    }

    textual_style_data::scrollbar_style_data& mutable_scrollbar()
    {
        return mutable_textual().scrollbar;
    }

    void reset_scrollbar_style()
    {
        if (auto* data = mutable_textual_if_present(); data != nullptr) {
            data->scrollbar = {};
        }
    }

    textual_style_data* mutable_textual_if_present()
    {
        if (textual_state == nullptr) return nullptr;
        if (textual_state.use_count() != 1) {
            textual_state =
                std::make_shared<textual_style_data>(*textual_state);
        }
        return textual_state.get();
    }

    bool has_textual_data() const noexcept
    {
        // This is an allocation-accounting predicate, not a semantic
        // "contains a non-empty token" predicate. A payload that has been
        // allocated and subsequently cleared still consumes its object and
        // shared_ptr control-block storage and must remain visible to metrics.
        return textual_state != nullptr;
    }

    const textual_style_data* textual_data_identity() const noexcept
    {
        return textual_state.get();
    }

    css_length border_top_left_radius_y() const noexcept
    {
        return textual_state != nullptr && textual_state->elliptical_border_radius
            ? textual_state->border_top_left_radius_y
            : border_top_left_radius;
    }

    css_length border_top_right_radius_y() const noexcept
    {
        return textual_state != nullptr && textual_state->elliptical_border_radius
            ? textual_state->border_top_right_radius_y
            : border_top_right_radius;
    }

    css_length border_bottom_right_radius_y() const noexcept
    {
        return textual_state != nullptr && textual_state->elliptical_border_radius
            ? textual_state->border_bottom_right_radius_y
            : border_bottom_right_radius;
    }

    css_length border_bottom_left_radius_y() const noexcept
    {
        return textual_state != nullptr && textual_state->elliptical_border_radius
            ? textual_state->border_bottom_left_radius_y
            : border_bottom_left_radius;
    }

    void set_vertical_corner_radii(
        css_length top_left,
        css_length top_right,
        css_length bottom_right,
        css_length bottom_left)
    {
        const auto equal = [](css_length first, css_length second) {
            return first.value == second.value
                && first.unit == second.unit
                && first.pixel_offset == second.pixel_offset;
        };
        const auto elliptical = !equal(top_left, border_top_left_radius)
            || !equal(top_right, border_top_right_radius)
            || !equal(bottom_right, border_bottom_right_radius)
            || !equal(bottom_left, border_bottom_left_radius);
        if (!elliptical) {
            if (auto* data = mutable_textual_if_present(); data != nullptr) {
                data->elliptical_border_radius = false;
            }
            return;
        }
        auto& data = mutable_textual();
        data.border_top_left_radius_y = top_left;
        data.border_top_right_radius_y = top_right;
        data.border_bottom_right_radius_y = bottom_right;
        data.border_bottom_left_radius_y = bottom_left;
        data.elliptical_border_radius = true;
    }

    void clear_vertical_corner_radii()
    {
        if (auto* data = mutable_textual_if_present(); data != nullptr) {
            data->elliptical_border_radius = false;
        }
    }
    // Keep small style state together instead of padding each scalar. Border
    // color and margin flags stay addressable for parsers that take bool&.
    display_mode display{display_mode::block};
    position_mode position{position_mode::normal};
    float_mode floating{float_mode::none};
    flex_direction direction{flex_direction::row};
    align_mode align_items{align_mode::stretch};
    align_mode align_self{align_mode::stretch};
    justify_mode justify_content{justify_mode::start};
    bool align_content_stretches : 1 {true};
    overflow_mode overflow_x{overflow_mode::visible};
    overflow_mode overflow_y{overflow_mode::visible};
    bool outline_current_color : 1 {false};
    bool transform_specified : 1 {false};
    // Retain whether transform-origin won the cascade independently from its
    // computed value. The initial 50% 50% value is otherwise indistinguishable
    // from an explicitly authored origin when detecting CSS compositions.
    bool transform_origin_specified : 1 {false};
    // currentColor is a used-value dependency, not a transparent color. Keep
    // it deferred so inherited color and declaration order resolve correctly.
    bool background_current_color : 1 {false};
    // The initial value of every border-*-color longhand is currentColor.
    // Keep that dependency deferred so declaration order and inherited color
    // are resolved at paint time rather than collapsed to transparent.
    bool border_left_current_color{true};
    bool border_top_current_color{true};
    bool border_right_current_color{true};
    bool border_bottom_current_color{true};
    bool box_shadow_present : 1 {false};
    bool box_shadow_inset : 1 {false};
    bool box_shadow_current_color : 1 {false};
    bool letter_spacing_specified : 1 {false};
    bool word_spacing_specified : 1 {false};
    // Keep the computed `auto` keyword distinct from its paint stacking level.
    // Collapsing both to integer zero made CSSOM unable to distinguish an
    // unspecified/root-inherited z-index from an authored `z-index: 0`.
    bool z_index_auto : 1 {true};
    std::array<bool, 4> border_dashed{}; // left, top, right, bottom
    bool clip : 1 {false};
    bool scroll_x_enabled : 1 {false};
    bool scroll_y_enabled : 1 {false};
    bool scrollbar_hidden : 1 {false};
    bool scrollbar_visibility_important : 1 {false};
    uint8_t important_margin_sides : 4 {0};
    bool visibility_hidden : 1 {false};
    bool visibility_specified : 1 {false};
    bool pointer_events_none : 1 {false};
    bool anchor_name_present : 1 {false};
    bool position_anchor_present : 1 {false};
    bool pointer_events_specified : 1 {false};
    bool flex_wrap : 1 {false};
    bool flex_reverse : 1 {false};
    bool align_self_specified : 1 {false};
    bool border_box : 1 {false};
    // Unlike transform_specified, an authored `transform: none` does not
    // establish a stacking context. Keep these hot flags in the existing
    // packed style state so compatibility does not increase every DOM node's
    // cross-library footprint.
    bool transform_stacking_context : 1 {false};
    // layout/paint containment establishes an atomic stacking context.
    bool contain_stacking_context : 1 {false};
    // CSS isolation is consulted on every retained paint-order walk, so keep
    // it in the existing packed hot flags rather than a token map lookup.
    bool isolation_stacking_context : 1 {false};
    bool will_change_stacking_context : 1 {false};
    bool content_visibility_hidden : 1 {false};
    bool interpolate_size_allow_keywords : 1 {false};
    // Margin parsing passes these four flags by reference, so unlike the other
    // hot boolean style state they remain addressable scalar values.
    bool margin_left_auto{false};
    bool margin_top_auto{false};
    bool margin_right_auto{false};
    bool margin_bottom_auto{false};
    bool table_layout_fixed : 1 {false};
    bool width_inherits : 1 {false};
    bool height_inherits : 1 {false};
    uint64_t inline_property_mask{0};
    uint64_t important_property_mask{0};
    bool aspect_ratio_inline{false};
    bool aspect_ratio_inline_important{false};
    bool aspect_ratio_important{false};
private:
    void ensure_unique_pseudo_elements()
    {
        if (pseudo_elements == nullptr) {
            pseudo_elements = std::make_shared<pseudo_element_pair>();
        } else if (pseudo_elements.use_count() != 1) {
            pseudo_elements = std::make_shared<pseudo_element_pair>(*pseudo_elements);
        }
    }

    // Generated pseudo-elements and authored placeholder paint are absent from
    // most DOM nodes. Keeping complete pseudo boxes inline cost 496 bytes on
    // every element. Copy-on-write preserves cheap style cloning while paying
    // for this cold state only when a supported pseudo participates in cascade.
    std::shared_ptr<pseudo_element_pair> pseudo_elements;
    // Transition/keyframe state is similarly cold. A complete animation_data
    // block is retained only for styles that author transition/animation
    // properties; style clones share it until a declaration mutates it.
    std::shared_ptr<animation_data> animation_state;
    // Custom properties are authored by a minority of nodes. Copy-on-write
    // keeps style snapshots cheap without embedding two empty hash tables in
    // every node.
    std::shared_ptr<custom_property_data> custom_property_state;
    // URL-backed artwork and its sizing/positioning tokens are absent from
    // most nodes. Keep the complete background-image block out of the hot
    // computed-style footprint.
    std::shared_ptr<background_image_data> background_image_state;
    // Grid track and placement data is likewise sparse in ordinary component
    // trees and large enough to keep out of every computed style.
    std::shared_ptr<grid_data> grid_state;
    // Keyword and authored-token strings are empty on most elements. Keeping
    // ten std::string objects inline cost 240 bytes on every DOM node.
    // Copy-on-write retains cheap style cloning and allocates the token block
    // only when one of these properties participates in the cascade.
    std::shared_ptr<textual_style_data> textual_state;
};

struct canvas_rect_command final {
    float x{0};
    float y{0};
    float width{0};
    float height{0};
    uint32_t rgba{0};
};

struct canvas_line_command final {
    float x1{0};
    float y1{0};
    float x2{0};
    float y2{0};
    float line_width{1};
    uint32_t rgba{0};
};

struct text_layout_fragment final {
    float x{0};
    float y{0};
    float width{0};
    float height{0};
    std::string text;
    size_t source_byte_start{0U};
    size_t source_byte_end{0U};
};

// One immutable dependency binding captured with the CPU scene. Resolving it
// never consults the live DOM or substitutes a newer canvas output.
struct gpu_canvas_scene_binding final {
    uint32_t node_id{};
    webscene::graphics::image_metadata metadata;
    std::shared_ptr<webscene_gpu_image_snapshot> pending;
    std::shared_ptr<const webscene_gpu_image_lease_v3> completed;
    uint64_t presentation_generation{};
    std::shared_ptr<const webscene_gpu_image_lease_v3> resolve() const {
        return pending ? pending->resolve() : completed;
    }
};

struct canvas_node_data final {
    bool externally_composited{false};
    webscene::graphics::canvas_backing backing;
    std::shared_ptr<const webscene_gpu_image_lease_v3> gpu_image;
    std::shared_ptr<webscene_gpu_image_snapshot> gpu_snapshot;
    std::shared_ptr<const webscene_gpu_image_lease_v3> gpu_presentation_image;
    void publish_gpu_image(std::shared_ptr<const webscene_gpu_image_lease_v3> image) {
        if (!image) throw std::invalid_argument("missing GPU canvas image");
        const auto m=image->value.describe();
        if (backing.mode()==webscene::graphics::canvas_context_mode::none
            || m.canvas!=backing.identity() || m.allocation_generation!=backing.allocation_generation()
            || !backing.accepts_completed_content(m.content_serial) || m.width!=backing.width() || m.height!=backing.height())
            throw std::invalid_argument("GPU image does not match canvas backing");
        if (gpu_image && gpu_image->value.describe().content_serial>m.content_serial)
            throw std::invalid_argument("GPU image publication cannot regress");
        gpu_image=std::move(image);
    }
    std::vector<canvas_rect_command> rects;
    std::vector<canvas_line_command> lines;
    uint64_t generation{1};
    std::vector<webscene_canvas_command> commands;
    std::vector<std::string> strings;
    std::unordered_map<std::string, uint32_t> string_indices;
    // Worker-owned derived state. Canvas commands append within a generation;
    // resets advance the generation before clearing the command list.
    mutable uint64_t dependency_generation{0};
    mutable size_t dependency_command_count{0};
    mutable std::unordered_set<uint32_t> canvas_dependencies;
#if defined(WEBSCENE_NATIVE_ENGINE_CERTIFICATION)
    uint64_t fill_rect_calls{0};
    uint64_t probable_volume_fill_rect_calls{0};
    std::unordered_map<uint64_t, uint64_t> probable_volume_by_generation;
    uint64_t fill_calls{0};
    uint64_t path_argument_fill_calls{0};
    uint64_t draw_image_calls{0};
    uint64_t canvas_draw_image_calls{0};
    uint64_t self_draw_image_calls{0};
    uint64_t fill_text_calls{0};
    uint64_t stroke_text_calls{0};
    uint64_t clear_rect_calls{0};
    uint64_t full_clear_calls{0};
    uint64_t full_clear_reset_calls{0};
    uint64_t full_clear_current_clip_calls{0};
    uint64_t full_clear_saved_clip_calls{0};
    uint64_t clear_bounds_rejected_calls{0};
    uint64_t max_clear_stack_depth{0};
    std::unordered_map<uint32_t, uint64_t> fill_rect_color_calls;
#endif
};

// Element attribute sets are generally tiny. A node-based unordered_map costs
// three pointers plus allocator/hash nodes even when empty, and scatters the
// common 1--4 attributes across allocations. A compact insertion-ordered
// vector reduces every dom_node's inline size and keeps lookup data contiguous.
// Attribute names are normalized by the HTML binding before reaching this
// container; XML case preservation therefore remains unchanged.
class attribute_collection final {
public:
    using value_type = std::pair<std::string, std::string>;
    using storage_type = std::vector<value_type>;
    using iterator = storage_type::iterator;
    using const_iterator = storage_type::const_iterator;

    attribute_collection() = default;
    attribute_collection(const attribute_collection& other)
        : values_(other.values_)
    {
        if (other.namespaces_ != nullptr) {
            namespaces_ = std::make_unique<namespace_state>(*other.namespaces_);
        }
    }
    attribute_collection& operator=(const attribute_collection& other)
    {
        if (this == &other) return *this;
        values_ = other.values_;
        namespaces_ = other.namespaces_ == nullptr
            ? nullptr
            : std::make_unique<namespace_state>(*other.namespaces_);
        return *this;
    }
    attribute_collection(attribute_collection&&) noexcept = default;
    attribute_collection& operator=(attribute_collection&&) noexcept = default;

    iterator begin() noexcept { return values_.begin(); }
    iterator end() noexcept { return values_.end(); }
    const_iterator begin() const noexcept { return values_.begin(); }
    const_iterator end() const noexcept { return values_.end(); }

    bool empty() const noexcept { return values_.empty(); }
    size_t size() const noexcept { return values_.size(); }
    size_t storage_bytes() const noexcept
    {
        auto result = values_.capacity() * sizeof(value_type);
        for (const auto& [name, value] : values_) {
            result += name.capacity() + value.capacity() + 2U;
        }
        if (namespaces_ != nullptr) {
            result += sizeof(namespace_state)
                + namespaces_->attributes.capacity() * sizeof(namespace_entry)
                + namespaces_->element_namespace_uri.capacity()
                + namespaces_->element_namespace_prefix.capacity() + 2U;
            for (const auto& entry : namespaces_->attributes) {
                result += entry.qualified_name.capacity()
                    + entry.local_name.capacity()
                    + entry.namespace_uri.capacity() + 3U;
            }
        }
        return result;
    }

    iterator find(std::string_view name) noexcept
    {
        return std::find_if(values_.begin(), values_.end(), [name](const auto& entry) {
            return entry.first == name;
        });
    }

    const_iterator find(std::string_view name) const noexcept
    {
        return std::find_if(values_.begin(), values_.end(), [name](const auto& entry) {
            return entry.first == name;
        });
    }

    bool contains(std::string_view name) const noexcept
    {
        return find(name) != end();
    }

    iterator find_expanded(
        std::string_view namespace_uri,
        std::string_view local_name) noexcept
    {
        const auto qualified = qualified_name(namespace_uri, local_name);
        return qualified.empty() ? end() : find(qualified);
    }

    const_iterator find_expanded(
        std::string_view namespace_uri,
        std::string_view local_name) const noexcept
    {
        const auto qualified = qualified_name(namespace_uri, local_name);
        return qualified.empty() ? end() : find(qualified);
    }

    std::string_view namespace_uri(std::string_view qualified_name) const noexcept
    {
        if (namespaces_ != nullptr) {
            const auto found = std::find_if(
                namespaces_->attributes.begin(), namespaces_->attributes.end(),
                [qualified_name](const auto& entry) {
                    return entry.qualified_name == qualified_name;
                });
            if (found != namespaces_->attributes.end()) return found->namespace_uri;
        }
        return {};
    }

    std::string_view local_name(std::string_view qualified_name) const noexcept
    {
        if (namespaces_ != nullptr) {
            const auto found = std::find_if(
                namespaces_->attributes.begin(), namespaces_->attributes.end(),
                [qualified_name](const auto& entry) {
                    return entry.qualified_name == qualified_name;
                });
            if (found != namespaces_->attributes.end()) return found->local_name;
        }
        return qualified_name;
    }

    std::string& set_namespaced(
        std::string qualified_name,
        std::string local_name,
        std::string namespace_uri,
        std::string value = {})
    {
        if (namespace_uri.empty()) {
            auto& result = (*this)[qualified_name];
            result = std::move(value);
            return result;
        }
        if (auto existing = find_expanded(namespace_uri, local_name);
            existing != end() && existing->first != qualified_name) {
            erase(existing->first);
        }
        auto& result = (*this)[qualified_name];
        result = std::move(value);
        if (namespaces_ == nullptr) {
            namespaces_ = std::make_unique<namespace_state>();
        }
        const auto known = std::find_if(
            namespaces_->attributes.begin(), namespaces_->attributes.end(),
            [&](const auto& entry) { return entry.qualified_name == qualified_name; });
        if (known == namespaces_->attributes.end()) {
            namespaces_->attributes.push_back({
                std::move(qualified_name),
                std::move(local_name),
                std::move(namespace_uri)});
        } else {
            known->local_name = std::move(local_name);
            known->namespace_uri = std::move(namespace_uri);
        }
        return result;
    }

    std::string_view element_namespace_uri() const noexcept
    {
        return namespaces_ == nullptr
            ? std::string_view{}
            : std::string_view(namespaces_->element_namespace_uri);
    }

    bool has_element_namespace() const noexcept
    {
        return namespaces_ != nullptr && namespaces_->has_element_namespace;
    }

    std::string_view element_namespace_prefix() const noexcept
    {
        return namespaces_ == nullptr
            ? std::string_view{}
            : std::string_view(namespaces_->element_namespace_prefix);
    }

    void set_element_namespace(std::string_view uri, std::string_view prefix)
    {
        if (namespaces_ == nullptr) {
            namespaces_ = std::make_unique<namespace_state>();
        }
        namespaces_->has_element_namespace = true;
        namespaces_->element_namespace_uri.assign(uri);
        namespaces_->element_namespace_prefix.assign(prefix);
    }

    void clear_element_namespace()
    {
        if (namespaces_ == nullptr) return;
        namespaces_->has_element_namespace = false;
        namespaces_->element_namespace_uri.clear();
        namespaces_->element_namespace_prefix.clear();
        release_empty_namespace_state();
    }

    std::string& operator[](std::string_view name)
    {
        if (auto known = find(name); known != end()) return known->second;
        values_.emplace_back(std::string(name), std::string{});
        return values_.back().second;
    }

    std::string& at(std::string_view name)
    {
        if (auto known = find(name); known != end()) return known->second;
        throw std::out_of_range("attribute not found");
    }

    const std::string& at(std::string_view name) const
    {
        if (auto known = find(name); known != end()) return known->second;
        throw std::out_of_range("attribute not found");
    }

    size_t erase(std::string_view name)
    {
        const auto known = find(name);
        if (known == end()) return 0;
        const auto erased_name = known->first;
        values_.erase(known);
        if (namespaces_ != nullptr) {
            std::erase_if(namespaces_->attributes, [&erased_name](const auto& entry) {
                return entry.qualified_name == erased_name;
            });
            release_empty_namespace_state();
        }
        return 1;
    }

    bool operator==(const attribute_collection& other) const noexcept
    {
        if (values_.size() != other.values_.size()) return false;
        return std::all_of(values_.begin(), values_.end(), [this, &other](const auto& entry) {
            const auto match = other.find(entry.first);
            return match != other.end() && match->second == entry.second
                && namespace_uri(entry.first) == other.namespace_uri(entry.first)
                && local_name(entry.first) == other.local_name(entry.first);
        });
    }

private:
    struct namespace_entry final {
        std::string qualified_name;
        std::string local_name;
        std::string namespace_uri;
    };
    struct namespace_state final {
        std::vector<namespace_entry> attributes;
        std::string element_namespace_uri;
        std::string element_namespace_prefix;
        bool has_element_namespace{false};
    };

    void release_empty_namespace_state()
    {
        if (namespaces_ != nullptr && namespaces_->attributes.empty()
            && !namespaces_->has_element_namespace
            && namespaces_->element_namespace_uri.empty()
            && namespaces_->element_namespace_prefix.empty()) {
            namespaces_.reset();
        }
    }

    std::string_view qualified_name(
        std::string_view namespace_uri,
        std::string_view local_name) const noexcept
    {
        if (namespace_uri.empty()) return local_name;
        if (namespaces_ == nullptr) return {};
        const auto found = std::find_if(
            namespaces_->attributes.begin(), namespaces_->attributes.end(),
            [&](const auto& entry) {
                return entry.namespace_uri == namespace_uri
                    && entry.local_name == local_name;
            });
        return found == namespaces_->attributes.end()
            ? std::string_view{}
            : std::string_view(found->qualified_name);
    }

    storage_type values_;
    std::unique_ptr<namespace_state> namespaces_;
};

enum class text_selection_direction : uint8_t {
    none,
    forward,
    backward
};

enum class dom_node_kind : uint8_t {
    element,
    text,
    comment,
    document_fragment,
    document_type,
    processing_instruction,
    internal
};

enum class script_execution_state : uint8_t {
    ready,
    already_started
};

struct dom_node final {
    // HTML tree-builder line at creation, not an exact authored token span.
    uint64_t parser_line{0};
    static constexpr std::string_view html_namespace_uri =
        "http://www.w3.org/1999/xhtml";

    struct authored_style_data final {
        std::unordered_map<std::string, std::string> declarations;
        std::unordered_set<std::string> important_declarations;
        // Declaration-block order matters when shorthand and longhand names
        // overlap. A changed CSSOM property becomes the latest declaration.
        std::vector<std::string> declaration_order;
        bool requires_full_replay{false};

        void record_declaration_order(std::string_view name)
        {
            const auto existing = std::find(
                declaration_order.begin(), declaration_order.end(), name);
            if (existing != declaration_order.end()) declaration_order.erase(existing);
            declaration_order.emplace_back(name);
            requires_full_replay = requires_full_replay || name == "all";
        }

        void erase_declaration(std::string_view name)
        {
            declarations.erase(std::string(name));
            important_declarations.erase(std::string(name));
            const auto existing = std::find(
                declaration_order.begin(), declaration_order.end(), name);
            if (existing != declaration_order.end()) declaration_order.erase(existing);
            // Removing a declaration can expose an earlier shorthand or
            // longhand whose retained computed field was overwritten.
            requires_full_replay = true;
        }

        template<typename Apply>
        void for_each_declaration(Apply&& apply) const
        {
            for (const auto& name : declaration_order) {
                const auto declaration = declarations.find(name);
                if (declaration != declarations.end()) {
                    apply(declaration->first, declaration->second);
                }
            }
            // Compatibility for internal call sites that seed declarations
            // directly. Parser and CSSOM entry points always record order.
            for (const auto& [name, value] : declarations) {
                if (std::find(
                        declaration_order.begin(), declaration_order.end(), name)
                    == declaration_order.end()) {
                    apply(name, value);
                }
            }
        }
    };

    struct table_layout_data final {
        std::vector<float> column_widths;
        size_t column_index{0};
        size_t column_span{1};
        size_t row_span{1};
        float row_height{0};
        float cell_height{0};
        float column_spacing{0};
        float row_spacing{0};
    };

    struct grid_layout_data final {
        std::vector<float> column_widths;
        float column_gap{0};
    };

    struct dialog_data final {
        std::string return_value;
        uint32_t previously_focused_id{};
        uint32_t backdrop_rgba{};
    };

    struct form_control_data final {
        std::string value;
        std::string custom_validation_message;
        uint32_t validation_anchor_id{0};
        uint16_t element_internals_validity_flags{0};
        size_t selection_start{0};
        size_t selection_end{0};
        uint8_t selection_start_utf16_suboffset{0};
        uint8_t selection_end_utf16_suboffset{0};
        text_selection_direction selection_direction{text_selection_direction::none};
        bool selection_explicitly_set{false};
        bool selectedness_initialized{false};
        bool selectedness{false};
        bool selection_explicitly_empty{false};
        bool checkedness_initialized{false};
        bool checkedness{false};
        bool indeterminate{false};
        bool value_initialized{false};
        bool dirty_value{false};
        bool value_changed_by_user{false};
        bool user_validity_interacted{false};
        bool form_associated_custom_element{false};
        bool input_focused{false};
        bool caret_visible{false};
    };

    struct replaced_image_data final {
        std::string source;
        std::string resolved_source;
        std::string markup;
        std::string view_box;
        float natural_width{0};
        float natural_height{0};
        bool encoded_raster{false};
        bool complete{false};
    };

    // Painted transition/keyframe state is needed only by nodes which have
    // authored animation data. Keeping it inline made every static DOM node
    // pay for three transition machines and two keyframe signatures.
    struct animation_runtime_data final {
        struct retained_filter_keyframe final {
            float offset{0};
            std::vector<retained_filter_function> functions;
            bool authored_none{false};
        };
        struct keyframe_animation_runtime final {
            std::string name;
            std::string signature;
            std::vector<retained_filter_keyframe> filter_keyframes;
            std::vector<retained_filter_function> filter_underlying;
            std::vector<retained_filter_function> painted_filter_functions;
            std::unordered_map<std::string, std::string> painted_custom_properties;
            std::unordered_map<std::string, std::string> underlying_custom_properties;
            double started_ms{0};
            double paused_at_ms{0};
            float painted_opacity{1};
            css_length painted_translation_x{};
            css_length painted_translation_y{};
            float painted_scale_x{1};
            float painted_scale_y{1};
            float painted_rotation_degrees{0};
            node_style::animation_data::fill_kind fill_mode{
                node_style::animation_data::fill_kind::none};
            bool active{false};
            bool filled{false};
            bool paused{false};
            bool filter_valid{false};
            bool end_event_sent{false};
        };
        struct pseudo_animation_runtime final {
            std::vector<keyframe_animation_runtime> keyframe_animations;
            std::vector<retained_filter_function> painted_filter_functions;
            css_length painted_translation_x{0, length_unit::pixels};
            css_length painted_translation_y{0, length_unit::pixels};
            float painted_scale_x{1};
            float painted_scale_y{1};
            float painted_rotation_degrees{0};
            float painted_opacity{1};
            bool opacity_override{false};
            bool transform_override{false};
            bool filter_override{false};
        };
        struct web_animation final {
            uint32_t id{0};
            node_style::animation_data::keyframe_animation effect;
            keyframe_animation_runtime runtime;
            bool finished{false};
        };
        css_length painted_transform_translate_x{};
        css_length painted_transform_translate_y{};
        css_length transform_animation_from_translate_x{};
        css_length transform_animation_from_translate_y{};
        css_length transform_animation_target_translate_x{};
        css_length transform_animation_target_translate_y{};
        float painted_transform_scale_x{1};
        float painted_transform_scale_y{1};
        float transform_animation_from_scale_x{1};
        float transform_animation_from_scale_y{1};
        float transform_animation_target_scale_x{1};
        float transform_animation_target_scale_y{1};
        float painted_transform_rotate_degrees{0};
        float transform_animation_from_degrees{0};
        float transform_animation_target_degrees{0};
        float transform_animation_duration_ms{0};
        float transform_animation_delay_ms{0};
        float transform_animation_x1{0.25F};
        float transform_animation_y1{0.1F};
        float transform_animation_x2{0.25F};
        float transform_animation_y2{1.0F};
        double transform_animation_started_ms{0};
        bool transform_animation_initialized{false};
        bool transform_animation_active{false};
        bool transform_animation_start_event_sent{false};
        css_length painted_left{};
        css_length left_animation_from{};
        css_length left_animation_target{};
        float left_animation_duration_ms{0};
        float left_animation_delay_ms{0};
        float left_animation_x1{0.25F};
        float left_animation_y1{0.1F};
        float left_animation_x2{0.25F};
        float left_animation_y2{1.0F};
        double left_animation_started_ms{0};
        bool left_animation_initialized{false};
        bool left_animation_active{false};
        bool left_animation_start_event_sent{false};
        css_length painted_top{};
        css_length top_animation_from{};
        css_length top_animation_target{};
        float top_animation_duration_ms{0};
        float top_animation_delay_ms{0};
        float top_animation_x1{0.25F};
        float top_animation_y1{0.1F};
        float top_animation_x2{0.25F};
        float top_animation_y2{1.0F};
        double top_animation_started_ms{0};
        bool top_animation_initialized{false};
        bool top_animation_active{false};
        bool top_animation_start_event_sent{false};
        float painted_opacity{1};
        float opacity_animation_from{1};
        float opacity_animation_target{1};
        float opacity_animation_duration_ms{0};
        float opacity_animation_delay_ms{0};
        float opacity_animation_x1{0.25F};
        float opacity_animation_y1{0.1F};
        float opacity_animation_x2{0.25F};
        float opacity_animation_y2{1.0F};
        double opacity_animation_started_ms{0};
        bool opacity_animation_initialized{false};
        bool opacity_animation_active{false};
        bool opacity_animation_start_event_sent{false};
        std::vector<keyframe_animation_runtime> keyframe_animations;
        std::vector<web_animation> web_animations;
        pseudo_animation_runtime before_pseudo;
        pseudo_animation_runtime after_pseudo;
        bool keyframe_opacity_override{false};
        bool keyframe_translation_override{false};
        bool keyframe_scale_override{false};
        bool keyframe_rotation_override{false};
        bool keyframe_filter_override{false};
        uint32_t painted_foreground_rgba{0};
        uint32_t color_animation_from_rgba{0};
        uint32_t color_animation_target_rgba{0};
        float color_animation_duration_ms{0};
        float color_animation_delay_ms{0};
        float color_animation_x1{0.25F};
        float color_animation_y1{0.1F};
        float color_animation_x2{0.25F};
        float color_animation_y2{1.0F};
        double color_animation_started_ms{0};
        bool color_animation_initialized{false};
        bool color_animation_active{false};
        bool color_animation_start_event_sent{false};
        uint32_t painted_background_rgba{0};
        uint32_t background_color_animation_from_rgba{0};
        uint32_t background_color_animation_target_rgba{0};
        float background_color_animation_duration_ms{0};
        float background_color_animation_delay_ms{0};
        float background_color_animation_x1{0.25F};
        float background_color_animation_y1{0.1F};
        float background_color_animation_x2{0.25F};
        float background_color_animation_y2{1.0F};
        double background_color_animation_started_ms{0};
        bool background_color_animation_initialized{false};
        bool background_color_animation_active{false};
        bool background_color_animation_start_event_sent{false};
        std::vector<retained_filter_function> painted_filter_functions;
        std::vector<retained_filter_function> filter_animation_from;
        std::vector<retained_filter_function> filter_animation_target;
        std::string filter_animation_target_value{"none"};
        float filter_animation_duration_ms{0};
        float filter_animation_delay_ms{0};
        float filter_animation_x1{0.25F};
        float filter_animation_y1{0.1F};
        float filter_animation_x2{0.25F};
        float filter_animation_y2{1.0F};
        double filter_animation_started_ms{0};
        bool filter_animation_initialized{false};
        bool filter_animation_active{false};
        bool filter_animation_start_event_sent{false};
        bool filter_animation_target_is_none{true};
        display_mode display_animation_target{display_mode::none};
        float display_animation_duration_ms{0};
        float display_animation_delay_ms{0};
        double display_animation_started_ms{0};
        bool display_animation_active{false};
        bool display_animation_start_event_sent{false};
        float details_content_painted_block_fraction{1};
        float details_content_block_from{1};
        float details_content_block_target{1};
        float details_content_block_duration_ms{0};
        float details_content_block_delay_ms{0};
        float details_content_block_x1{0.25F};
        float details_content_block_y1{0.1F};
        float details_content_block_x2{0.25F};
        float details_content_block_y2{1.0F};
        double details_content_block_started_ms{0};
        float details_content_painted_opacity{1};
        float details_content_opacity_from{1};
        float details_content_opacity_target{1};
        float details_content_opacity_duration_ms{0};
        float details_content_opacity_delay_ms{0};
        float details_content_opacity_x1{0.25F};
        float details_content_opacity_y1{0.1F};
        float details_content_opacity_x2{0.25F};
        float details_content_opacity_y2{1.0F};
        double details_content_opacity_started_ms{0};
        bool details_content_initialized{false};
        bool details_content_block_active{false};
        bool details_content_opacity_active{false};
        bool details_content_block_start_event_sent{false};
        bool details_content_opacity_start_event_sent{false};
    };

    uint32_t id{0};
    dom_node_kind kind{dom_node_kind::element};
    // Script execution history survives reparenting. Group it with the node
    // kind and flags to use the alignment gap before the string fields.
    script_execution_state script_state{script_execution_state::ready};
    // Records that the current used block size came from a definite
    // containing-block/flex constraint rather than max-content expansion.
    // Descendant percentage and overflow sizing must follow the used size
    // even when this node's authored height remains `auto`.
    bool used_height_is_definite : 1 {false};
    bool visible : 1 {true};
    // Temporary layout nodes created for ::before/::after are principal
    // generated boxes, not anonymous whitespace text.  Keep that distinction
    // even when content is empty so authored dimensions can participate in
    // flex/grid sizing.
    bool generated_pseudo_box : 1 {false};
    // XML documents preserve qualified/tag and attribute name case. HTML nodes
    // continue to apply the ASCII case-insensitive name rules at the binding.
    bool xml_mode : 1 {false};
    // Entry-transition state is two bits on the node instead of an allocation
    // on every static style. `css_was_rendered` changes only when the used
    // display state reaches or leaves `none`.
    bool css_cascade_initialized : 1 {false};
    bool css_was_rendered : 1 {false};
    // Retained scrollbar pseudo state is independent of the host element's
    // :hover/:active state. These use the remaining bits in the existing node
    // flag byte and therefore do not increase the hot dom_node footprint.
    bool scrollbar_thumb_hovered : 1 {false};
    bool scrollbar_thumb_active : 1 {false};
    std::string tag;
    std::string id_attribute;
    std::string class_name;
    std::string text_content;
    attribute_collection attributes;
    std::string_view namespace_uri() const noexcept
    {
        if (attributes.has_element_namespace()) {
            return attributes.element_namespace_uri();
        }
        return kind == dom_node_kind::element ? html_namespace_uri : std::string_view{};
    }

    std::string_view namespace_prefix() const noexcept
    {
        return attributes.element_namespace_prefix();
    }

    void set_namespace(std::string_view uri, std::string_view prefix = {})
    {
        if (kind == dom_node_kind::element
            && uri == html_namespace_uri && prefix.empty()) {
            attributes.clear_element_namespace();
        } else {
            attributes.set_element_namespace(uri, prefix);
        }
    }

    // HTML is represented by the null state, so ordinary elements pay one
    // pointer rather than two inline std::string objects. Foreign/XML
    // namespaces remain lossless and allocate only on the uncommon path.
    const authored_style_data& authored_style() const noexcept
    {
        static const authored_style_data empty;
        return authored_style_state == nullptr ? empty : *authored_style_state;
    }

    authored_style_data& mutable_authored_style()
    {
        if (authored_style_state == nullptr) {
            authored_style_state = std::make_unique<authored_style_data>();
        }
        return *authored_style_state;
    }

    bool has_authored_style() const noexcept
    {
        return authored_style_state != nullptr
            && (!authored_style_state->declarations.empty()
                || !authored_style_state->important_declarations.empty());
    }

    void clear_authored_style() noexcept
    {
        authored_style_state.reset();
    }

    std::unique_ptr<authored_style_data> authored_style_state;
    dom_node* parent{nullptr};
    // HTMLTemplateElement content is a separate document fragment. It is
    // allocated by native_document and therefore has the same stable address
    // and lifetime as ordinary nodes.
    dom_node* template_contents{nullptr};
    std::vector<dom_node*> children;
    node_style style{};
    layout_rect layout{};
    layout_rect list_marker_layout{};
    // Highest stacking level represented by this paint subtree. A node with
    // its own z-index remains the root of that stacking context; transparent
    // wrappers inherit the highest positive descendant for scene ordering.
    int32_t paint_z_index{0};
    bool paints_after_retained_canvas{false};
    bool contains_retained_canvas{false};
    std::vector<text_layout_fragment> text_layout_fragments;
    // Resolved table geometry is projected onto the semantic table boxes so
    // row groups and rows can arrange against one shared column grid. Ordinary
    // nodes never need this vector or the five placement values.
    const table_layout_data& table_layout() const noexcept
    {
        static const table_layout_data empty;
        return table_layout_state == nullptr ? empty : *table_layout_state;
    }

    table_layout_data& mutable_table_layout()
    {
        if (table_layout_state == nullptr) {
            table_layout_state = std::make_unique<table_layout_data>();
        }
        return *table_layout_state;
    }

    bool has_table_layout() const noexcept
    {
        return table_layout_state != nullptr;
    }

    std::unique_ptr<table_layout_data> table_layout_state;
    const grid_layout_data& grid_layout() const noexcept
    {
        static const grid_layout_data empty;
        return grid_layout_state == nullptr ? empty : *grid_layout_state;
    }

    grid_layout_data& mutable_grid_layout()
    {
        if (grid_layout_state == nullptr) {
            grid_layout_state = std::make_unique<grid_layout_data>();
        }
        return *grid_layout_state;
    }

    bool has_grid_layout() const noexcept
    {
        return grid_layout_state != nullptr;
    }

    void clear_grid_layout() noexcept
    {
        grid_layout_state.reset();
    }

    std::unique_ptr<grid_layout_data> grid_layout_state;
    // Live value/selection/checked/focus state is absent from ordinary DOM
    // nodes. Option selectedness and checkedness remain separate from their
    // authored attributes inside this cold record.
    const form_control_data& form_control() const noexcept
    {
        static const form_control_data empty;
        return form_control_state == nullptr ? empty : *form_control_state;
    }

    form_control_data& mutable_form_control()
    {
        if (form_control_state == nullptr) {
            form_control_state = std::make_unique<form_control_data>();
        }
        return *form_control_state;
    }

    bool has_form_control() const noexcept
    {
        return form_control_state != nullptr;
    }

    std::unique_ptr<form_control_data> form_control_state;
    // Dialog state is independent of authored attributes and survives wrapper GC.
    std::unique_ptr<dialog_data> dialog_state;

    const replaced_image_data& replaced_image() const noexcept
    {
        static const replaced_image_data empty;
        return replaced_image_state == nullptr
            ? empty
            : *replaced_image_state;
    }

    replaced_image_data& mutable_replaced_image()
    {
        if (replaced_image_state == nullptr) {
            replaced_image_state = std::make_unique<replaced_image_data>();
        }
        return *replaced_image_state;
    }

    void clear_replaced_image() noexcept
    {
        replaced_image_state.reset();
    }

    std::unique_ptr<replaced_image_data> replaced_image_state;
    const canvas_node_data& canvas() const noexcept
    {
        static const canvas_node_data empty;
        return canvas_data == nullptr ? empty : *canvas_data;
    }

    canvas_node_data& mutable_canvas()
    {
        if (canvas_data == nullptr) {
            canvas_data = std::make_unique<canvas_node_data>();
        }
        return *canvas_data;
    }

    bool has_canvas_data() const noexcept
    {
        return canvas_data != nullptr;
    }

    std::unique_ptr<canvas_node_data> canvas_data;
    const animation_runtime_data* animation_runtime() const noexcept
    {
        return animation_runtime_state.get();
    }

    animation_runtime_data* animation_runtime() noexcept
    {
        return animation_runtime_state.get();
    }

    animation_runtime_data& mutable_animation_runtime()
    {
        if (animation_runtime_state == nullptr) {
            animation_runtime_state = std::make_unique<animation_runtime_data>();
        }
        return *animation_runtime_state;
    }

    bool has_animation_runtime() const noexcept
    {
        return animation_runtime_state != nullptr;
    }

    css_length painted_transform_translate_x_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->transform_animation_initialized
            ? animation_runtime_state->painted_transform_translate_x
            : style.transform_translate_x;
    }

    css_length painted_transform_translate_y_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->transform_animation_initialized
            ? animation_runtime_state->painted_transform_translate_y
            : style.transform_translate_y;
    }

    float painted_transform_scale_x_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->transform_animation_initialized
            ? animation_runtime_state->painted_transform_scale_x
            : style.transform_scale_x;
    }

    float painted_transform_scale_y_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->transform_animation_initialized
            ? animation_runtime_state->painted_transform_scale_y
            : style.transform_scale_y;
    }

    float painted_transform_rotation_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->transform_animation_initialized
            ? animation_runtime_state->painted_transform_rotate_degrees
            : style.transform_rotate_degrees;
    }

    float painted_opacity_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->opacity_animation_initialized
            ? animation_runtime_state->painted_opacity
            : style.opacity;
    }

    display_mode computed_display_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->display_animation_active
            ? animation_runtime_state->display_animation_target
            : style.display;
    }

    uint32_t painted_foreground_value() const noexcept
    {
        return animation_runtime_state != nullptr
                && animation_runtime_state->color_animation_initialized
            ? animation_runtime_state->painted_foreground_rgba
            : style.foreground_rgba;
    }

    uint32_t painted_background_value(uint32_t resolved_current_color) const noexcept
    {
        if (animation_runtime_state != nullptr
            && animation_runtime_state->background_color_animation_initialized
            && (animation_runtime_state->background_color_animation_active
                || !style.background_current_color)) {
            return animation_runtime_state->painted_background_rgba;
        }
        return style.background_current_color
            ? resolved_current_color
            : style.background_rgba;
    }

    bool has_painted_rotation_keyframe_override_value() const noexcept
    {
        return animation_runtime_state != nullptr
            && animation_runtime_state->keyframe_rotation_override;
    }

    bool has_painted_filter_override_value() const noexcept
    {
        return animation_runtime_state != nullptr
            && (animation_runtime_state->filter_animation_active
                || animation_runtime_state->keyframe_filter_override);
    }

    bool transform_animation_active_value() const noexcept
    {
        return animation_runtime_state != nullptr
            && animation_runtime_state->transform_animation_active;
    }

    bool color_animation_active_value() const noexcept
    {
        return animation_runtime_state != nullptr
            && animation_runtime_state->color_animation_active;
    }

    std::span<const retained_filter_function> painted_filter_functions_value()
        const noexcept
    {
        if (!has_painted_filter_override_value()) return {};
        return animation_runtime_state->painted_filter_functions;
    }

    std::unique_ptr<animation_runtime_data> animation_runtime_state;
    float scroll_left{0};
    float scroll_top{0};
    float scroll_content_width{0};
    float scroll_content_height{0};
    float scroll_viewport_width{0};
    float scroll_viewport_height{0};
};

display_mode blockified_display(const dom_node& node) noexcept;
const dom_node& css_document_element(const dom_node& node) noexcept;
float document_root_font_size(const dom_node& node) noexcept;

inline const dom_node* first_details_summary(const dom_node& details) noexcept
{
    if (details.tag != "details") return nullptr;
    for (const auto* child : details.children) {
        if (child != nullptr && child->kind == dom_node_kind::element
            && child->tag == "summary") return child;
    }
    return nullptr;
}

inline bool is_details_content_child(
    const dom_node& details,
    const dom_node& child) noexcept
{
    return details.tag == "details" && &child != first_details_summary(details);
}

inline bool details_content_is_suppressed(const dom_node& details) noexcept
{
    if (details.tag != "details") return false;
    if (const auto* animation = details.animation_runtime();
        animation != nullptr && animation->details_content_initialized
            && (animation->details_content_block_active
                || animation->details_content_opacity_active
                || animation->details_content_painted_block_fraction > 0.001F)) {
        return false;
    }
    if (!details.attributes.contains("open")) return true;
    const auto& content = details.style.details_content_pseudo();
    return content.present && content.block_size_zero && content.overflow_hidden;
}

inline float details_content_used_block_fraction(const dom_node& details) noexcept
{
    if (const auto* animation = details.animation_runtime();
        animation != nullptr && animation->details_content_initialized) {
        return std::clamp(
            animation->details_content_painted_block_fraction, 0.0F, 1.0F);
    }
    return details.style.details_content_pseudo().block_size_zero ? 0.0F : 1.0F;
}

inline float details_content_used_opacity(const dom_node& details) noexcept
{
    if (const auto* animation = details.animation_runtime();
        animation != nullptr && animation->details_content_initialized) {
        return std::clamp(animation->details_content_painted_opacity, 0.0F, 1.0F);
    }
    return details.style.details_content_pseudo().opacity;
}

inline bool resolved_right_to_left(const dom_node& node) noexcept
{
    for (auto* current = &node; current != nullptr; current = current->parent) {
        const auto direction = current->attributes.find("dir");
        if (direction == current->attributes.end()) continue;
        auto value = direction->second;
        std::transform(value.begin(), value.end(), value.begin(), [](unsigned char character) {
            return static_cast<char>(std::tolower(character));
        });
        if (value == "rtl") return true;
        if (value == "ltr") return false;
    }
    return false;
}

inline std::string_view resolved_text_wrap_mode(const dom_node& node) noexcept
{
    for (auto* current = &node; current != nullptr; current = current->parent) {
        const auto& value = current->style.textual().text_wrap;
        if (!value.empty()) return value;
    }
    return "wrap";
}

inline std::string_view resolved_caret_color_token(const dom_node& node) noexcept
{
    for (auto* current = &node; current != nullptr; current = current->parent) {
        const auto& effects = current->style.textual().effect_values;
        const auto value = effects.find("caret-color");
        if (value != effects.end()) return value->second;
    }
    return "auto";
}

// Shared by retained layout/paint and the V8-free CSS service contract so the
// contract exercises the production marker-suppression path.
std::string list_marker_text(const dom_node& node);

class native_document final {
public:
    struct custom_highlight_range final {
        uint32_t root_id{};
        uint32_t start_node_id{};
        uint32_t end_node_id{};
        size_t start_offset{};
        size_t end_offset{};
        uint32_t foreground_rgba{};
        uint32_t background_rgba{};
        int32_t priority{};
        uint32_t registry_order{};
        bool foreground_specified{false};
        bool background_specified{false};
        bool operator==(const custom_highlight_range&) const = default;
    };

    // Shadow DOM state is kept entirely outside dom_node. A light-DOM-only
    // document therefore preserves both sizeof(dom_node) and every per-node
    // allocation. The side table is instantiated only by attachShadow().
    struct shadow_dom_data final {
        dom_node* root{nullptr};
        dom_node* host{nullptr};
        dom_node* assigned_slot{nullptr};
        std::vector<dom_node*> assigned_nodes;
        bool open{true};
        bool delegates_focus{false};
    };

    struct allocation_metrics final {
        uint64_t node_count{0};
        uint64_t node_object_size_bytes{0};
        uint64_t node_object_bytes{0};
        uint64_t node_pool_reserved_bytes{0};
        uint64_t node_pool_peak_bytes{0};
        uint64_t layout_scratch_reserved_bytes{0};
        uint64_t layout_scratch_peak_bytes{0};
        uint64_t element_node_count{0};
        uint64_t text_node_count{0};
        uint64_t comment_node_count{0};
        uint64_t document_type_node_count{0};
        uint64_t other_node_count{0};
        uint64_t table_layout_node_count{0};
        uint64_t table_layout_storage_bytes{0};
        uint64_t form_control_node_count{0};
        uint64_t form_control_storage_bytes{0};
        uint64_t attribute_node_count{0};
        uint64_t attribute_entry_count{0};
        uint64_t attribute_storage_bytes{0};
        uint64_t pseudo_element_pair_count{0};
        uint64_t pseudo_element_storage_bytes{0};
        uint64_t animation_data_count{0};
        uint64_t animation_storage_bytes{0};
        uint64_t animation_runtime_count{0};
        uint64_t animation_runtime_storage_bytes{0};
        uint64_t custom_property_node_count{0};
        uint64_t custom_property_entry_count{0};
        uint64_t custom_property_storage_bytes{0};
        uint64_t background_image_data_count{0};
        uint64_t background_image_storage_bytes{0};
        uint64_t grid_data_count{0};
        uint64_t grid_storage_bytes{0};
        uint64_t textual_style_data_count{0};
        uint64_t textual_style_storage_bytes{0};
        uint64_t authored_style_node_count{0};
        uint64_t authored_style_entry_count{0};
        uint64_t authored_style_storage_bytes{0};
        uint64_t shadow_dom_role_count{0};
        uint64_t shadow_dom_storage_bytes{0};
        uint64_t canvas_node_count{0};
        uint64_t canvas_storage_bytes{0};
        uint64_t text_measurement_cache_entry_count{0};
        uint64_t text_measurement_cache_storage_bytes{0};
    };

    struct transition_event_record final {
        uint32_t node_id{0};
        std::string type;
        std::string property_name;
        float elapsed_time_seconds{0};
    };

    struct animation_event_record final {
        uint32_t node_id{0};
        std::string type;
        std::string animation_name;
        float elapsed_time_seconds{0};
        std::string pseudo_element;
    };

    struct web_animation_event_record final {
        uint32_t node_id{0};
        uint32_t animation_id{0};
        bool canceled{false};
    };

    enum class web_animation_command : uint8_t {
        play,
        pause,
        cancel,
        finish,
        seek
    };

    struct web_animation_state final {
        double current_time_ms{0};
        bool paused{false};
        bool finished{false};
    };

    explicit native_document(
        webscene_text_measure_callback text_measure_callback = nullptr,
        void* text_measure_user_data = nullptr);

    void invalidate_font_measurements() { text_measurement_cache_.clear(); }

    dom_node& body() noexcept;
    const dom_node& body() const noexcept;
    dom_node& create_element(std::string tag);
    dom_node& create_node(dom_node_kind kind, std::string name = {});
    bool append_child(dom_node& parent, dom_node& child);
    bool parser_append_child(dom_node& parent, dom_node& child) noexcept;
    bool parser_insert_before(dom_node& sibling, dom_node& child) noexcept;
    bool parser_remove_from_parent(dom_node& child) noexcept;
    bool parser_reparent_children(dom_node& source, dom_node& destination) noexcept;
    dom_node& parser_template_contents(dom_node& element);
    bool has_shadow_dom() const noexcept;
    const shadow_dom_data* shadow_dom(const dom_node& node) const noexcept;
    shadow_dom_data& mutable_shadow_dom(dom_node& node);
    bool is_shadow_root(const dom_node& node) const noexcept;
    dom_node* containing_shadow_root(dom_node& node) const noexcept;
    const dom_node* containing_shadow_root(const dom_node& node) const noexcept;
    const std::vector<dom_node*>& composed_children(const dom_node& node) const noexcept;
    std::vector<dom_node*>& composed_children(dom_node& node) noexcept;
    void refresh_shadow_distributions();
    dom_node* composed_parent(dom_node& node) const noexcept;
    const dom_node* composed_parent(const dom_node& node) const noexcept;
    dom_node* event_parent(dom_node& node) const noexcept;
    const dom_node* event_parent(const dom_node& node) const noexcept;
    dom_node* dom_parent(dom_node& node) const noexcept;
    const dom_node* dom_parent(const dom_node& node) const noexcept;
    void remove_all_children(dom_node& parent);
    size_t erase_detached_subtree(dom_node& root);
    size_t erase_detached_subtrees(const std::vector<dom_node*>& roots);
    dom_node* find_by_native_id(uint32_t id) noexcept;
    dom_node* find_by_id(const std::string& id) noexcept;
    std::vector<dom_node*> query_selector_all(dom_node& root, const std::string& selector);
    std::vector<const dom_node*> query_selector_all(
        const dom_node& root,
        const std::string& selector) const;
    bool register_modal_dialog(dom_node& scope, dom_node& dialog);
    void unregister_modal_dialog(const dom_node& dialog);
    void unregister_modal_subtree(const dom_node& root);
    const dom_node* active_modal_dialog(const dom_node& scope) const noexcept;
    bool is_modal_dialog(const dom_node& node) const noexcept;
    bool is_in_modal_layer(const dom_node& node) const noexcept;
    bool is_inert(const dom_node& node) const noexcept;
    void show_validation_message(
        const dom_node& target, const dom_node& anchor, std::string message);
    bool clear_validation_message() noexcept;
    uint32_t validation_message_target_id() const noexcept;
    uint32_t validation_message_anchor_id() const noexcept;
    dom_node* hit_test(dom_node& root, float x, float y);
    void clear();
    void set_custom_highlight_ranges(
        std::vector<custom_highlight_range> ranges);
    void layout(float viewport_width, float viewport_height);
    void build_scene(
        std::vector<webscene_scene_command>& commands,
        std::vector<webscene_scene_string>& strings,
        std::vector<char>& string_bytes, bool ordered_canvas = false, bool capture_gpu_outputs = false) const;
    // Engine-thread publication: validates document ownership and backing version,
    // then requests a scene without forcing style/layout work.
    void publish_gpu_canvas_image(dom_node& node,std::shared_ptr<const webscene_gpu_image_lease_v3> image);
    bool validate_gpu_canvas_binding(const gpu_canvas_scene_binding& binding) const;
    void build_gpu_canvas_bindings(std::vector<gpu_canvas_scene_binding>& bindings) const;
    void build_gpu_canvas_images(std::vector<std::shared_ptr<const webscene_gpu_image_lease_v3>>& images) const;
    void build_canvas_layouts(std::vector<webscene_canvas_layout>& layouts) const;
    void build_canvas_display_lists(
        std::vector<webscene_canvas_layer>& layers,
        std::vector<webscene_canvas_command>& canvas_commands,
        std::vector<webscene_scene_string>& strings,
        std::vector<char>& string_bytes) const;
    void retain_canvas_for_export(dom_node& node) noexcept;
    bool release_canvas_export(uint32_t node_id) noexcept;

    uint64_t layout_passes() const noexcept;
#if defined(WEBSCENE_NATIVE_ENGINE_CERTIFICATION)
    uint64_t intrinsic_size_cache_hits() const noexcept;
    uint64_t intrinsic_size_cache_misses() const noexcept;
#endif
#if defined(WEBSCENE_NATIVE_ENGINE_INTRINSIC_SIZE_DIRECT_CACHE_BENCHMARK)
    uint64_t intrinsic_size_direct_cache_hits() const noexcept;
    uint64_t intrinsic_size_hash_lookups() const noexcept;
#endif
#if defined(WEBSCENE_NATIVE_ENGINE_INTRINSIC_SIZE_BRANCH_BENCHMARK)
    std::array<uint64_t, 17U> intrinsic_size_branch_counts() const noexcept;
#endif
#if defined(WEBSCENE_NATIVE_ENGINE_INTRINSIC_VIEW_BOX_BENCHMARK)
    std::array<uint64_t, 4U> intrinsic_view_box_parse_counts() const noexcept;
#endif
    size_t node_count() const noexcept;
    std::span<dom_node* const> media_elements() const noexcept { return auxiliary_nodes_ ? std::span<dom_node* const>(auxiliary_nodes_->media) : std::span<dom_node* const>{}; }
    allocation_metrics read_allocation_metrics() const noexcept;
    size_t count_tag(const std::string& tag) const noexcept;
    size_t sum_attribute_bytes(const std::string& tag, const std::string& attribute) const noexcept;
    std::string first_attribute(const std::string& tag, const std::string& attribute) const;
    std::string describe_busiest_canvas() const;
    layout_rect busiest_canvas_layout() const noexcept;
    uint64_t scene_generation() const noexcept;
    void mark_scene_changed() noexcept;
    bool has_canvas_references(uint32_t node_id) const;
    bool dirty() const noexcept;
    void mark_dirty() noexcept;
    void set_scroll_offset(dom_node& node, float left, float top) noexcept;
    void mark_out_of_flow_geometry_dirty(dom_node& node) noexcept;
    bool can_reuse_client_geometry(const dom_node& node) const noexcept;
    void signal_animation_frame(double timestamp_ms) noexcept;
    void reset_detached_style_state(dom_node& root);
    void update_discrete_display_transition(
        dom_node& node, display_mode previous_display);
    void update_details_content_transition(
        dom_node& node,
        const node_style::pseudo_element_pair::details_content_element& previous);
    void prime_starting_style(dom_node& node, const node_style& starting_style);
    void update_style_animations(dom_node& node);
    bool advance_animations() noexcept;
    bool has_active_animations() const noexcept;
    std::vector<transition_event_record> take_transition_events();
    std::vector<animation_event_record> take_animation_events();
    bool create_web_animation(
        dom_node& node,
        uint32_t id,
        node_style::animation_data::keyframe_animation effect);
    bool control_web_animation(
        uint32_t id,
        web_animation_command command,
        double seek_time_ms = 0);
    std::optional<web_animation_state> web_animation_status(uint32_t id) const;
    std::vector<uint32_t> web_animation_ids(const dom_node& node) const;
    void cancel_web_animations(dom_node& root, bool include_descendants);
    std::vector<web_animation_event_record> take_web_animation_events();
    float measure_inline_content_width(const dom_node& node) const;
    size_t text_caret_offset_at_x(const dom_node& node, float x) const;
    webscene_text_metrics measure_text(
        std::string_view value,
        std::string_view family,
        float font_size,
        int32_t font_weight,
        float letter_spacing = 0.0F,
        float word_spacing = 0.0F) const;

    static css_length parse_length(const std::string& value);
    float resolve_used_length(
        const dom_node& context,
        css_length value,
        float available,
        float fallback) const
    {
        return resolve_length(context, value, available, fallback);
    }
    static void parse_transform_translate(
        const std::string& value,
        css_length& translate_x,
        css_length& translate_y,
        float& scale_x,
        float& scale_y,
        float& rotate_degrees);
    static void parse_transform_origin(
        const std::string& value,
        css_length& origin_x,
        css_length& origin_y);
    static uint32_t parse_color(const std::string& value);
    static std::string serialize_filter_functions(
        std::span<const retained_filter_function> functions);

private:
    struct shadow_dom_storage final {
        std::unordered_map<uint32_t, shadow_dom_data> node_data;
    };

    class tracking_memory_resource final : public std::pmr::memory_resource {
    public:
        size_t reserved_bytes() const noexcept { return reserved_bytes_; }
        size_t peak_bytes() const noexcept { return peak_bytes_; }

    private:
        void* do_allocate(size_t bytes, size_t alignment) override
        {
            auto* allocation =
                std::pmr::new_delete_resource()->allocate(bytes, alignment);
            reserved_bytes_ += bytes;
            peak_bytes_ = std::max(peak_bytes_, reserved_bytes_);
            return allocation;
        }

        void do_deallocate(
            void* allocation,
            size_t bytes,
            size_t alignment) override
        {
            std::pmr::new_delete_resource()->deallocate(
                allocation,
                bytes,
                alignment);
            reserved_bytes_ -= std::min(reserved_bytes_, bytes);
        }

        bool do_is_equal(
            const std::pmr::memory_resource& other) const noexcept override
        {
            return this == &other;
        }

        size_t reserved_bytes_{0};
        size_t peak_bytes_{0};
    };

    struct layout_scratch_storage final {
        tracking_memory_resource upstream;
        std::pmr::unsynchronized_pool_resource pool{&upstream};
        // Populated only by documents that author named anchors. String views
        // point into stable computed style storage for the duration of layout.
        std::unordered_map<std::string_view, layout_rect> named_anchors;
        bool unresolved_named_anchor{false};
    };

    // dom_node has one fixed allocation size and stable-address lifetime.
    // A general-purpose pmr pool still performs a pool/chunk search for every
    // deallocation on libc++, which made detached-tree sweeping proportional
    // to a very expensive allocator operation per node. Keep node pages and a
    // direct free list instead: reclamation becomes O(1), freed slots are
    // reused, and complete document teardown can still return every page.
    class node_memory_resource final : public std::pmr::memory_resource {
    public:
        explicit node_memory_resource(std::pmr::memory_resource* upstream)
            : upstream_(upstream)
        {
        }

        ~node_memory_resource() override { release(); }

        void release() noexcept
        {
            for (auto* allocation : chunks_) {
                upstream_->deallocate(
                    allocation,
                    chunk_bytes,
                    alignof(dom_node));
            }
            chunks_.clear();
            free_blocks_ = nullptr;
        }

    private:
        struct free_block final {
            free_block* next{nullptr};
        };

        static constexpr size_t blocks_per_chunk = 64U;
        static constexpr size_t block_bytes = sizeof(dom_node);
        static constexpr size_t chunk_bytes = block_bytes * blocks_per_chunk;

        void replenish()
        {
            auto* chunk = static_cast<std::byte*>(
                upstream_->allocate(chunk_bytes, alignof(dom_node)));
            try {
                chunks_.push_back(chunk);
            } catch (...) {
                upstream_->deallocate(chunk, chunk_bytes, alignof(dom_node));
                throw;
            }
            for (size_t index = 0; index < blocks_per_chunk; ++index) {
                auto* block = reinterpret_cast<free_block*>(
                    chunk + index * block_bytes);
                block->next = free_blocks_;
                free_blocks_ = block;
            }
        }

        void* do_allocate(size_t bytes, size_t alignment) override
        {
            if (bytes != block_bytes || alignment > alignof(dom_node)) {
                return upstream_->allocate(bytes, alignment);
            }
            if (free_blocks_ == nullptr) replenish();
            auto* result = free_blocks_;
            free_blocks_ = free_blocks_->next;
            return result;
        }

        void do_deallocate(
            void* allocation,
            size_t bytes,
            size_t alignment) override
        {
            if (allocation == nullptr) return;
            if (bytes != block_bytes || alignment > alignof(dom_node)) {
                upstream_->deallocate(allocation, bytes, alignment);
                return;
            }
            auto* block = static_cast<free_block*>(allocation);
            block->next = free_blocks_;
            free_blocks_ = block;
        }

        bool do_is_equal(
            const std::pmr::memory_resource& other) const noexcept override
        {
            return this == &other;
        }

        std::pmr::memory_resource* upstream_{nullptr};
        std::vector<void*> chunks_;
        free_block* free_blocks_{nullptr};
    };

    struct node_deleter final {
        std::pmr::memory_resource* resource{nullptr};

        void operator()(dom_node* node) const noexcept
        {
            if (node == nullptr) return;
            std::destroy_at(node);
            resource->deallocate(node, sizeof(dom_node), alignof(dom_node));
        }
    };

    using node_pointer = std::unique_ptr<dom_node, node_deleter>;

    struct text_measurement_key final {
        std::string text;
        std::string family;
        float font_size{0};
        int32_t font_weight{0};
        float letter_spacing{0};
        float word_spacing{0};

        bool operator==(const text_measurement_key&) const = default;
    };

    struct text_measurement_key_view final {
        std::string_view text;
        std::string_view family;
        float font_size{0};
        int32_t font_weight{0};
        float letter_spacing{0};
        float word_spacing{0};
    };

    struct text_measurement_key_hash final {
        using is_transparent = void;

        template <typename Key>
        size_t operator()(const Key& value) const noexcept
        {
            auto result = std::hash<std::string_view>{}(value.text);
            const auto mix = [&result](size_t next) {
                result ^= next + 0x9e3779b9U + (result << 6U) + (result >> 2U);
            };
            mix(std::hash<std::string_view>{}(value.family));
            mix(std::hash<float>{}(value.font_size));
            mix(std::hash<int32_t>{}(value.font_weight));
            mix(std::hash<float>{}(value.letter_spacing));
            mix(std::hash<float>{}(value.word_spacing));
            return result;
        }
    };

    struct text_measurement_key_equal final {
        using is_transparent = void;

        template <typename Left, typename Right>
        bool operator()(const Left& left, const Right& right) const noexcept
        {
            return std::string_view(left.text) == std::string_view(right.text)
                && std::string_view(left.family) == std::string_view(right.family)
                && left.font_size == right.font_size
                && left.font_weight == right.font_weight
                && left.letter_spacing == right.letter_spacing
                && left.word_spacing == right.word_spacing;
        }
    };

    struct intrinsic_size_key final {
        const dom_node* node{nullptr};
        bool horizontal{false};

        bool operator==(const intrinsic_size_key&) const = default;
    };

    struct intrinsic_size_key_hash final {
        size_t operator()(const intrinsic_size_key& value) const noexcept
        {
            auto result = std::hash<const dom_node*>{}(value.node);
            const auto mix = [&result](size_t next) {
                result ^= next + 0x9e3779b9U + (result << 6U) + (result >> 2U);
            };
            mix(std::hash<bool>{}(value.horizontal));
            return result;
        }
    };

    struct intrinsic_size_cache_entry final {
        uint64_t generation{0};
        float available{0};
        float size{0};
    };

#if !defined(WEBSCENE_NATIVE_ENGINE_INTRINSIC_SIZE_HASH_CACHE_CONTROL)
    struct intrinsic_size_direct_node_cache final {
        uint64_t generation{0};
        std::array<float, 2U> available{};
        std::array<float, 2U> size{};
    };
#endif

    webscene_text_metrics measure_text(
        std::string_view value,
        const dom_node& node) const;
    webscene_text_metrics_with_font measure_run(
        std::string_view value,
        std::string_view family,
        float font_size,
        int32_t font_weight,
        float letter_spacing,
        float word_spacing) const;
    float measure_text_width(
        std::string_view value,
        const dom_node& node) const
    {
        return measure_text(value, node).advance_width;
    }
    std::vector<std::string> wrap_text_lines(
        const std::string& value,
        float available_width,
        const dom_node& node,
        bool allow_wrap) const;
    std::vector<std::pair<size_t, size_t>> break_text_segments(
        std::string_view value,
        float available_width,
        const dom_node& node) const;
    float resolve_length(
        const dom_node& context,
        css_length value,
        float available,
        float fallback) const;
    float resolve_length(css_length value, float available, float fallback) const;
    float resolve_vertical_padding(const dom_node& node, css_length value,
        float available, float fallback) const;
    bool parse_foreground_filters(
        const dom_node& node,
        std::string_view value,
        std::vector<retained_filter_function>& result) const;
    static bool is_specified(css_length value);
    float intrinsic_size(
        const dom_node& node,
        bool horizontal,
        float available);
    float min_content_inline_size(
        const dom_node& node,
        float available);
    float compute_intrinsic_size(
        const dom_node& node,
        bool horizontal,
        float available,
        const dom_node* collapsed_start = nullptr);
    const dom_node* adjoining_first_child(const dom_node& wrapper) const;
    void layout_children(dom_node& parent, const dom_node* collapsed_start = nullptr);
    void layout_child(
        dom_node& child,
        const layout_rect& available,
        layout_rect assigned,
        bool assigned_height_is_definite = false,
        const dom_node* collapsed_start = nullptr);
    void append_scene(
        const dom_node& node,
        std::vector<webscene_scene_command>& commands,
        std::vector<webscene_scene_string>& strings,
        std::vector<char>& string_bytes,
        bool inherited_visibility_hidden,
        bool defer_fixed_descendants,
        bool defer_positive_descendants = false,
        const dom_node* paint_target = nullptr,
        const node_style::pseudo_element* paint_pseudo_target = nullptr,
        bool ordered_canvas = false,
        bool paint_modal_root = false,
        bool capture_gpu_outputs = false) const;
    static bool matches_selector(const dom_node& node, const std::string& selector);
    static void collect_matches(
        dom_node& node,
        const std::string& selector,
        std::vector<dom_node*>& result);
    static void collect_matches(
        const dom_node& node,
        const std::string& selector,
        std::vector<const dom_node*>& result);
    dom_node* hit_test_node(
        dom_node& node,
        float x,
        float y,
        bool inherited_visibility_hidden,
        bool inherited_pointer_events_none,
        bool ignore_own_clip = false) noexcept;
    bool is_connected(const dom_node& node) const noexcept;
    bool participates_in_animation_frame(
        const dom_node& node) const noexcept;
    bool intersects_visible_paint_area(
        const dom_node& node) const noexcept;

    // DOM nodes require stable addresses but are frequently created and
    // detached in component workloads. Allocate fixed-size nodes in bounded
    // chunks so freed slots are reused without returning to the process
    // allocator for every mutation. nodes_ is destroyed before node_pool_.
    tracking_memory_resource node_pool_upstream_;
    node_memory_resource node_pool_{&node_pool_upstream_};
    std::vector<node_pointer> nodes_;
    std::unique_ptr<shadow_dom_storage> shadow_dom_storage_;
    // Native IDs are monotonically assigned and are used on hot event and
    // detached-wrapper paths. Keep a sparse direct index rather than scanning
    // every live allocation for each lookup. Detached tail entries are
    // trimmed when possible so short-lived text-node churn does not retain an
    // ever-growing pointer table.
    std::vector<dom_node*> native_id_index_;
    struct modal_dialog_entry final { uint32_t scope_id; uint32_t dialog_id; };
    struct validation_message_state final {
        uint32_t target_id{};
        uint32_t anchor_id{};
        std::string message;
    };
    // Most documents never open a modal. Keep the container allocation lazy
    // and its implementation-specific vector footprint out of every document.
    struct auxiliary_nodes {
        std::vector<modal_dialog_entry> dialogs;
        std::vector<dom_node*> media;
        std::optional<validation_message_state> validation_message;
        std::vector<custom_highlight_range> custom_highlights;
        std::vector<web_animation_event_record> web_animation_events;
        std::unordered_map<uint32_t, uint32_t> web_animation_nodes;
    };
    std::unique_ptr<auxiliary_nodes> auxiliary_nodes_;
    std::span<const modal_dialog_entry> modal_dialogs() const noexcept {
        return auxiliary_nodes_ ? std::span<const modal_dialog_entry>(auxiliary_nodes_->dialogs)
                              : std::span<const modal_dialog_entry>{};
    }
#if !defined(WEBSCENE_NATIVE_ENGINE_INTRINSIC_SIZE_HASH_CACHE_CONTROL)
    // Mirror the native-ID index so intrinsic lookup remains direct without
    // making every DOM node pay a cross-library object-footprint tax. The
    // shared generation keeps each two-axis entry to 24 bytes instead of the
    // previous 32-byte pair of per-axis generations.
    std::unique_ptr<std::vector<intrinsic_size_direct_node_cache>>
        intrinsic_size_direct_cache_;
#endif
    dom_node* body_{nullptr};
    uint32_t retained_export_canvas_id_{0};
    float viewport_width_{1};
    float viewport_height_{1};
    uint32_t next_node_id_{1};
    uint64_t layout_passes_{0};
    double animation_frame_timestamp_ms_{0};
    double last_animation_advance_timestamp_ms_{
        std::numeric_limits<double>::quiet_NaN()};
    mutable bool active_animation_demand_cache_{false};
    mutable bool active_animation_demand_cache_valid_{false};
    std::vector<transition_event_record> transition_events_;
    // Finite keyframe completion is uncommon, so keep its queue lazy. A
    // vector here would add its full implementation-specific footprint to
    // every document, including documents that never run an animation.
    std::unique_ptr<std::vector<animation_event_record>> animation_events_;
    static constexpr size_t maximum_live_web_animations = 1024U;
    // Script-created animations are opt-in. Keep their event queue and direct
    // ID index behind one lazy allocation so ordinary documents pay neither
    // heap storage nor another pointer in the native document shell. They
    // share the existing document auxiliary allocation.
    webscene_text_measure_callback text_measure_callback_{nullptr};
    void* text_measure_user_data_{nullptr};
    mutable std::unordered_map<
        text_measurement_key,
        webscene_text_metrics_with_font,
        text_measurement_key_hash,
        text_measurement_key_equal> text_measurement_cache_;
#if defined(WEBSCENE_NATIVE_ENGINE_INTRINSIC_SIZE_HASH_CACHE_CONTROL)
    std::unique_ptr<std::unordered_map<
        intrinsic_size_key,
        intrinsic_size_cache_entry,
        intrinsic_size_key_hash>> intrinsic_size_cache_;
#endif
    // Layout containers are short-lived but recur at every resize/animation
    // pass. Cache their allocator blocks per document so identical passes do
    // not repeatedly enter the process allocator. The storage is lazy to keep
    // never-laid-out documents pay-for-use and the document footprint bounded.
    std::unique_ptr<layout_scratch_storage> layout_scratch_;
    uint64_t intrinsic_size_cache_generation_{0};
    uint64_t intrinsic_size_cache_next_generation_{0};
#if defined(WEBSCENE_NATIVE_ENGINE_CERTIFICATION)
    uint64_t intrinsic_size_cache_hits_{0};
    uint64_t intrinsic_size_cache_misses_{0};
#endif
#if defined(WEBSCENE_NATIVE_ENGINE_INTRINSIC_SIZE_DIRECT_CACHE_BENCHMARK)
    uint64_t intrinsic_size_direct_cache_hits_{0};
    uint64_t intrinsic_size_hash_lookups_{0};
#endif
    bool dirty_{true};
    bool globally_dirty_{true};
    uint64_t scene_generation_{1};
    std::vector<dom_node*> out_of_flow_geometry_dirty_roots_;
};

// Compatibility work must remain pay-for-use. Guard the 64-bit cold-path
// footprint so new web-facing state cannot silently become a per-node or
// per-document tax on every hosted component. Use upper budgets rather than
// ABI-specific equalities: libc++, libstdc++, and MSVC intentionally use
// different std::string and container representations.
static_assert(
    sizeof(void*) != 8 || sizeof(dom_node) <= 1088,
    "dom_node exceeded its cross-library 64-bit footprint budget");
static_assert(
    sizeof(void*) != 8 || sizeof(dom_node::form_control_data) <= 128,
    "form-control state exceeded its cross-library 64-bit footprint budget");
static_assert(
    sizeof(void*) != 8 || sizeof(native_document) <= 384,
    "native_document exceeded its cross-library 64-bit footprint budget");

} // namespace webscene_native
