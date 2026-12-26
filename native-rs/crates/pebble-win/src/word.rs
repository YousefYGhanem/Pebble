//! Fix in Word (native/*.cs and app/main/ai/word.ts): Word's own automation, late-bound through IDispatch, so nothing
//! is needed beyond Word itself. Fixes go in as tracked changes (Review, Track Changes); you accept or reject each in Word.
use crate::window;
use windows::Win32::System::Com::{
    CLSIDFromProgID, COINIT_APARTMENTTHREADED, CoInitializeEx, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT,
    DISPPARAMS, EXCEPINFO, IDispatch,
};
use windows::Win32::System::Ole::GetActiveObject;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Interface, PCWSTR, w};

/// Same cut as pebble_ai::word::MAX_TEXT (pebble-win does not depend on pebble-ai).
const MAX_TEXT: usize = 30_000;
const NOT_OPEN: &str = "Open the document in Word first.";
const DISPID_PROPERTYPUT: i32 = -3;

/// The open document's name and text (at most 30 000 characters, paragraphs split by newlines).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc { pub name: String, pub text: String }

/// Is this window Word's?
pub fn is_word(hwnd: isize) -> bool {
    window::list().iter().any(|w| w.hwnd == hwnd && w.process.to_ascii_lowercase().contains("winword"))
}

/// Calls a method or reads/writes a property by name. Arguments go in order; COM wants them reversed.
fn call(obj: &IDispatch, name: PCWSTR, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Result<VARIANT, String> {
    unsafe {
        let mut id = 0;
        obj.GetIDsOfNames(&windows::core::GUID::zeroed(), &name, 1, 0, &mut id).map_err(|e| e.message())?;
        let mut rev: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let mut put = DISPID_PROPERTYPUT;
        let put_flag = flags == DISPATCH_PROPERTYPUT;
        let params = DISPPARAMS {
            rgvarg: if rev.is_empty() { std::ptr::null_mut() } else { rev.as_mut_ptr() },
            rgdispidNamedArgs: if put_flag { &mut put } else { std::ptr::null_mut() },
            cArgs: rev.len() as u32,
            cNamedArgs: put_flag as u32,
        };
        let (mut out, mut ex) = (VARIANT::default(), EXCEPINFO::default());
        obj.Invoke(id, &windows::core::GUID::zeroed(), 0, flags, &params, Some(&mut out), Some(&mut ex), None)
            .map_err(|e| if ex.bstrDescription.is_empty() { e.message() } else { String::from_utf16_lossy(&ex.bstrDescription) })?;
        Ok(out)
    }
}

fn get(obj: &IDispatch, name: PCWSTR) -> Result<VARIANT, String> { call(obj, name, DISPATCH_PROPERTYGET, &[]) }
fn get_obj(obj: &IDispatch, name: PCWSTR, args: &[VARIANT]) -> Result<IDispatch, String> {
    let v = call(obj, name, DISPATCH_PROPERTYGET, args)?;
    IDispatch::try_from(&v).map_err(|e| e.message())
}
fn get_str(obj: &IDispatch, name: PCWSTR) -> Result<String, String> {
    BSTR::try_from(&get(obj, name)?).map(|b| String::from_utf16_lossy(&b)).map_err(|e| e.message())
}

/// Word's running instance; its documents.
fn documents() -> Result<(IDispatch, i32), String> {
    unsafe {
        // a thread that already has COM in another mode is fine: the error is only about the mode
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let clsid = CLSIDFromProgID(w!("Word.Application")).map_err(|_| NOT_OPEN.to_string())?;
        let mut unk = None;
        GetActiveObject(&clsid, None, &mut unk).map_err(|_| NOT_OPEN.to_string())?;
        let app: IDispatch = unk.ok_or(NOT_OPEN)?.cast().map_err(|_| NOT_OPEN.to_string())?;
        let n = i32::try_from(&get(&get_obj(&app, w!("Documents"), &[])?, w!("Count"))?).unwrap_or(0);
        if n == 0 { return Err(NOT_OPEN.into()) }
        Ok((app, n))
    }
}

/// The window title is this document's: the name followed by Word's " - " (or " [Compatibility Mode]"), so "Report"
/// never matches the window of "Report 2".
fn titled(title: &str, name: &str) -> bool {
    title.strip_prefix(name).is_some_and(|rest| rest.trim_start().starts_with(['-', '[']) && rest.starts_with(' '))
}

/// The document a window shows: Word titles it "Name.docx - Word" (or without the extension); no match, the active one.
fn doc_for(hwnd: Option<isize>, name: Option<&str>) -> Result<IDispatch, String> {
    let (app, n) = documents()?;
    let docs = get_obj(&app, w!("Documents"), &[])?;
    let title = hwnd.and_then(|h| window::list().into_iter().find(|w| w.hwnd == h)).map(|w| w.title.to_lowercase());
    for i in 1..=n {
        let Ok(d) = get_obj(&docs, w!("Item"), &[i.into()]) else { continue };
        let Ok(dn) = get_str(&d, w!("Name")) else { continue };
        let by_name = name.is_some_and(|x| x == dn);
        let stem = dn.rsplit_once('.').map_or(dn.as_str(), |(s, _)| s).to_lowercase();
        let by_title = title.as_ref().is_some_and(|t| titled(t, &dn.to_lowercase()) || !stem.is_empty() && titled(t, &stem));
        if by_name || by_title { return Ok(d) }
    }
    get_obj(&app, w!("ActiveDocument"), &[])
}

/// Reads the document shown in that Word window (the active one when it can't be told).
pub fn read(hwnd: isize) -> Result<Doc, String> {
    let d = doc_for(Some(hwnd), None)?;
    let range = get_obj(&d, w!("Content"), &[])?;
    let text = get_str(&range, w!("Text"))?;
    let text: String = text.replace('\r', "\n").chars().take(MAX_TEXT).collect();
    Ok(Doc { name: get_str(&d, w!("Name"))?, text })
}

/// Puts the fixes in as tracked changes, each replaced once, in order; the document's own Track Changes setting is
/// restored after. `fixes` are (find, replace) pairs. Returns how many were found and replaced.
pub fn apply(hwnd: isize, doc_name: &str, fixes: &[(String, String)]) -> Result<usize, String> {
    let d = doc_for(Some(hwnd), Some(doc_name))?;
    let was = get(&d, w!("TrackRevisions"))?;
    call(&d, w!("TrackRevisions"), DISPATCH_PROPERTYPUT, &[true.into()])?;
    let done = (|| {
        let mut applied = 0;
        for (find_text, replace_text) in fixes {
            let find = get_obj(&get_obj(&d, w!("Content"), &[])?, w!("Find"), &[])?;
            let _ = call(&find, w!("ClearFormatting"), DISPATCH_METHOD, &[]);
            // ^ is Word's escape character in Find (^p = paragraph mark): double it
            let (a, b) = (find_text.replace('^', "^^"), replace_text.replace('^', "^^"));
            // Execute(FindText, MatchCase, MatchWholeWord, MatchWildcards, MatchSoundsLike, MatchAllWordForms, Forward, Wrap=wdFindStop, Format, ReplaceWith, Replace=wdReplaceOne)
            let args: [VARIANT; 11] = [a.as_str().into(), true.into(), false.into(), false.into(), false.into(), false.into(), true.into(), 0.into(), false.into(), b.as_str().into(), 1.into()];
            if bool::try_from(&call(&find, w!("Execute"), DISPATCH_METHOD, &args)?).unwrap_or(false) { applied += 1 }
        }
        Ok(applied)
    })();
    let _ = call(&d, w!("TrackRevisions"), DISPATCH_PROPERTYPUT, &[was]);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_names_its_own_document_not_one_that_starts_the_same() {
        assert!(titled("report.docx - word", "report.docx") && titled("report - word", "report"));
        assert!(titled("old [compatibility mode] - word", "old"));
        assert!(!titled("report 2 - word", "report") && !titled("reports - word", "report"));
    }
}
