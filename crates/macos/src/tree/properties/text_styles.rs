//! The formatting of a text element's content, read as one attributed string.
//!
//! The accessibility layer sends alignment as left 0, right 1, center 2 on
//! every architecture, which is not `NSTextAlignment` on Apple silicon. It
//! sends colors as sRGB components labelled with a generic RGB profile, so the
//! components are used as they are and never converted.

use crate::tree::AXElement;
use crate::tree::properties::ax_absence::is_absent_attribute_error;
use crate::tree::properties::cf_type::borrowed_cf_dictionary;
use crate::tree::properties::text_insertion::copy_for_range;
use crate::tree::surface_read;
use agent_desktop_core::{
    AdapterError, Deadline, TextStyle, TextStyleCollector, TextStyleRead, text_styles_unavailable,
};
use core_foundation::{
    attributed_string::CFAttributedString,
    base::{CFType, TCFType},
    boolean::CFBoolean,
    dictionary::CFDictionary,
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use core_foundation_sys::{
    attributed_string::{
        CFAttributedStringGetAttributesAndLongestEffectiveRange, CFAttributedStringGetString,
    },
    base::{CFGetTypeID, CFRange, CFTypeRef},
    string::CFStringGetCharacters,
};
use core_graphics::color::CGColor;

type Attributes = CFDictionary<CFString, CFType>;

const ITALIC_TRAIT: u32 = 1;
const BOLD_TRAIT: u32 = 1 << 1;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateWithName(name: CFStringRef, size: f64, matrix: *const f64) -> CFTypeRef;
    fn CTFontCopyPostScriptName(font: CFTypeRef) -> CFStringRef;
    fn CTFontGetSymbolicTraits(font: CFTypeRef) -> u32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorGetNumberOfComponents(color: CFTypeRef) -> usize;
    fn CGColorGetComponents(color: CFTypeRef) -> *const f64;
}

/// Reads up to `max_chars` UTF-16 units from `offset` in one request.
pub(crate) fn read(
    element: &AXElement,
    offset: usize,
    max_chars: usize,
    deadline: Deadline,
) -> Result<TextStyleRead, AdapterError> {
    for attribute in ["AXRole", "AXSubrole"] {
        let role = surface_read::string(element, attribute, deadline)?;
        if role.as_deref() == Some("AXSecureTextField") {
            return Err(text_styles_unavailable());
        }
    }
    let mut collector =
        TextStyleCollector::new(offset, max_chars, character_count(element, deadline)?);
    let Some(window) = collector.unread() else {
        return Ok(collector.finish());
    };
    const STYLED: &str = "AXAttributedStringForRange";
    let styled = copy_for_range(element, STYLED, window.start, window.len(), deadline)
        .map_err(|error| read_error(STYLED, error))?
        .downcast::<CFAttributedString>()
        .ok_or_else(text_styles_unavailable)?;
    let length = whole_characters(&styled);
    let mut at = 0;
    while at < length && collector.unread().is_some() {
        let (end, attributes) = run_at(&styled, at, length);
        let style = attributes.map(|found| style(&found)).unwrap_or_default();
        collector.push(window.start + end, text(&styled, at, end), style);
        at = end;
    }
    Ok(collector.finish())
}

fn character_count(element: &AXElement, deadline: Deadline) -> Result<usize, AdapterError> {
    const COUNT: &str = "AXNumberOfCharacters";
    surface_read::ensure_before_deadline(deadline)?;
    let attribute = CFString::new(COUNT);
    let (error, raw) =
        super::ax_ipc::copy_attribute_value(element, attribute.as_concrete_TypeRef(), deadline);
    let value = (!raw.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(raw) });
    if error != accessibility_sys::kAXErrorSuccess {
        return Err(read_error(COUNT, error));
    }
    value
        .and_then(|value| value.downcast::<CFNumber>()?.to_i64())
        .and_then(|count| usize::try_from(count).ok())
        .ok_or_else(text_styles_unavailable)
}

fn read_error(attribute: &str, error: i32) -> AdapterError {
    if is_absent_attribute_error(error)
        || error == accessibility_sys::kAXErrorParameterizedAttributeUnsupported
    {
        return text_styles_unavailable();
    }
    surface_read::map_error(attribute, error)
}

/// The length of the reply without a surrogate pair the window cut in half,
/// so the next read starts on the whole character.
fn whole_characters(styled: &CFAttributedString) -> usize {
    let length = usize::try_from(styled.char_len()).unwrap_or(0);
    let mut last = [0_u16];
    if length > 1 {
        copy_units(styled, length - 1, &mut last);
    }
    length - usize::from((0xD800..0xDC00).contains(&last[0]))
}

fn run_at(styled: &CFAttributedString, at: usize, length: usize) -> (usize, Option<Attributes>) {
    let mut effective = CFRange::init(0, 0);
    let attributes = unsafe {
        CFAttributedStringGetAttributesAndLongestEffectiveRange(
            styled.as_concrete_TypeRef(),
            at as isize,
            CFRange::init(at as isize, (length - at) as isize),
            &mut effective,
        )
    };
    let end = usize::try_from(effective.location + effective.length).unwrap_or(length);
    (
        end.clamp(at + 1, length),
        borrowed_cf_dictionary(attributes.cast()),
    )
}

fn text(styled: &CFAttributedString, start: usize, end: usize) -> String {
    let mut units = vec![0_u16; end - start];
    copy_units(styled, start, &mut units);
    String::from_utf16_lossy(&units)
}

fn copy_units(styled: &CFAttributedString, start: usize, units: &mut [u16]) {
    unsafe {
        CFStringGetCharacters(
            CFAttributedStringGetString(styled.as_concrete_TypeRef()),
            CFRange::init(start as isize, units.len() as isize),
            units.as_mut_ptr(),
        );
    }
}

fn style(attributes: &Attributes) -> TextStyle {
    let number = |key| find(attributes, key)?.downcast::<CFNumber>()?.to_i64();
    let font =
        find(attributes, "AXFont").and_then(|font| borrowed_cf_dictionary(font.as_CFTypeRef()));
    let named = |key| {
        let value = find(font.as_ref()?, key)?;
        Some(value.downcast::<CFString>()?.to_string())
    };
    let traits = named("AXFontName").and_then(|name| symbolic_traits(&name));
    let has = |key, bit| flag(attributes, key).or(traits.map(|traits| traits & bit != 0));
    TextStyle {
        font_family: named("AXFontFamily"),
        font_size_pt: font
            .as_ref()
            .and_then(|font| find(font, "AXFontSize")?.downcast::<CFNumber>()?.to_f64()),
        bold: has("AXFontBold", BOLD_TRAIT),
        italic: has("AXFontItalic", ITALIC_TRAIT),
        underline: flag(attributes, "AXUnderline"),
        strikethrough: flag(attributes, "AXStrikethrough"),
        color_hex: find(attributes, "AXForegroundColor").and_then(|color| color_hex(&color)),
        list_style: number("AXListItemLevel").map(|_| "list"),
        alignment: number("AXATextAlignmentValue").and_then(alignment),
    }
}

fn find(attributes: &Attributes, key: &str) -> Option<CFType> {
    attributes
        .find(CFString::new(key))
        .map(|value| value.clone())
}

fn flag(attributes: &Attributes, key: &str) -> Option<bool> {
    let value = find(attributes, key)?;
    match value.downcast::<CFBoolean>() {
        Some(set) => Some(set.into()),
        None => Some(value.downcast::<CFNumber>()?.to_i64()? != 0),
    }
}

fn color_hex(color: &CFType) -> Option<String> {
    let raw = color.as_CFTypeRef();
    if unsafe { CFGetTypeID(raw) } != CGColor::type_id() {
        return None;
    }
    let components = unsafe { CGColorGetComponents(raw) };
    if components.is_null() {
        return None;
    }
    hex_color(unsafe { std::slice::from_raw_parts(components, CGColorGetNumberOfComponents(raw)) })
}

/// Bold and italic of an installed font, by its PostScript name. A private
/// system name covers every weight, and a font this process cannot load is
/// replaced by another, so both are unknown instead of guessed.
fn symbolic_traits(name: &str) -> Option<u32> {
    if name.starts_with('.') {
        return None;
    }
    let wanted = CFString::new(name);
    unsafe {
        let font = CTFontCreateWithName(wanted.as_concrete_TypeRef(), 0.0, std::ptr::null());
        if font.is_null() {
            return None;
        }
        let font = CFType::wrap_under_create_rule(font);
        let loaded = CTFontCopyPostScriptName(font.as_CFTypeRef());
        if loaded.is_null() || CFString::wrap_under_create_rule(loaded) != wanted {
            return None;
        }
        Some(CTFontGetSymbolicTraits(font.as_CFTypeRef()))
    }
}

fn hex_color(components: &[f64]) -> Option<String> {
    let (red, green, blue) = match *components {
        [gray, _] => (gray, gray, gray),
        [red, green, blue, _] => (red, green, blue),
        _ => return None,
    };
    let byte = |component: f64| (component.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!(
        "#{:02X}{:02X}{:02X}",
        byte(red),
        byte(green),
        byte(blue)
    ))
}

fn alignment(value: i64) -> Option<&'static str> {
    match value {
        0 => Some("left"),
        1 => Some("right"),
        2 => Some("center"),
        3 => Some("justified"),
        4 => Some("natural"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "text_styles_tests.rs"]
mod tests;
