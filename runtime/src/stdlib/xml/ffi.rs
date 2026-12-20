//! Narrow-char, Linux ABI from the bundled expat.h. All pointers to strings
//! and content models are borrowed only until the respective callback returns.
use super::*;

#[repr(C)]
pub struct Encoding {
    pub map: [i32; 256],
    pub data: Ptr,
    pub convert: Option<unsafe extern "C" fn(Ptr, Str) -> i32>,
    pub release: Option<unsafe extern "C" fn(Ptr)>,
}

#[repr(C)]
pub struct Model {
    pub kind: i32,
    pub quant: i32,
    pub name: Str,
    pub count: u32,
    pub children: *const Model,
}

unsafe extern "C" {
    pub fn XML_ParserCreate(encoding: Str) -> Ptr;
    pub fn XML_ParserCreateNS(encoding: Str, sep: c_char) -> Ptr;
    pub fn XML_ParserFree(parser: Ptr);
    pub fn XML_ExternalEntityParserCreate(parser: Ptr, context: Str, encoding: Str) -> Ptr;
    pub fn XML_UseForeignDTD(parser: Ptr, enable: u8) -> i32;
    pub fn XML_SetNotStandaloneHandler(
        parser: Ptr,
        handler: Option<unsafe extern "C" fn(Ptr) -> i32>,
    );
    pub fn XML_SetBillionLaughsAttackProtectionActivationThreshold(
        parser: Ptr,
        threshold: u64,
    ) -> u8;
    pub fn XML_SetBillionLaughsAttackProtectionMaximumAmplification(parser: Ptr, factor: f32)
    -> u8;
    pub fn XML_SetAllocTrackerActivationThreshold(parser: Ptr, threshold: u64) -> u8;
    pub fn XML_SetAllocTrackerMaximumAmplification(parser: Ptr, factor: f32) -> u8;
    pub fn XML_SetUserData(parser: Ptr, sink: Ptr);
    pub fn XML_SetReturnNSTriplet(parser: Ptr, triples: i32);
    pub fn XML_SetBase(parser: Ptr, base: Str) -> i32;
    pub fn XML_SetEncoding(parser: Ptr, enc: Str) -> i32;
    pub fn XML_SetParamEntityParsing(parser: Ptr, how: i32) -> i32;
    pub fn XML_SetReparseDeferralEnabled(parser: Ptr, enable: u8) -> u8;
    pub fn XML_Parse(parser: Ptr, s: Str, len: i32, done: i32) -> i32;
    pub fn XML_GetCurrentByteIndex64(parser: Ptr) -> i64;
    pub fn XML_GetCurrentLineNumber64(parser: Ptr) -> u64;
    pub fn XML_GetCurrentColumnNumber64(parser: Ptr) -> u64;
    pub fn XML_GetSpecifiedAttributeCount(parser: Ptr) -> i32;
    pub fn XML_GetErrorCode(parser: Ptr) -> i32;
    pub fn XML_ErrorString(code: i32) -> Str;
    pub fn XML_FreeContentModel(parser: Ptr, model: *mut Model);
    pub fn XML_SetElementHandler(
        parser: Ptr,
        start: Option<unsafe extern "C" fn(Ptr, Str, *const Str)>,
        end: Option<unsafe extern "C" fn(Ptr, Str)>,
    );
    pub fn XML_SetCharacterDataHandler(
        parser: Ptr,
        data: Option<unsafe extern "C" fn(Ptr, Str, i32)>,
    );
    pub fn XML_SetNamespaceDeclHandler(
        parser: Ptr,
        start: Option<unsafe extern "C" fn(Ptr, Str, Str)>,
        end: Option<unsafe extern "C" fn(Ptr, Str)>,
    );
    pub fn XML_SetCommentHandler(parser: Ptr, comment: Option<unsafe extern "C" fn(Ptr, Str)>);
    pub fn XML_SetProcessingInstructionHandler(
        parser: Ptr,
        pi: Option<unsafe extern "C" fn(Ptr, Str, Str)>,
    );
    pub fn XML_SetCdataSectionHandler(
        parser: Ptr,
        start: Option<unsafe extern "C" fn(Ptr)>,
        end: Option<unsafe extern "C" fn(Ptr)>,
    );
    pub fn XML_SetDoctypeDeclHandler(
        parser: Ptr,
        start: Option<unsafe extern "C" fn(Ptr, Str, Str, Str, i32)>,
        end: Option<unsafe extern "C" fn(Ptr)>,
    );
    pub fn XML_SetXmlDeclHandler(
        parser: Ptr,
        decl: Option<unsafe extern "C" fn(Ptr, Str, Str, i32)>,
    );
    pub fn XML_SetSkippedEntityHandler(
        parser: Ptr,
        decl: Option<unsafe extern "C" fn(Ptr, Str, i32)>,
    );
    pub fn XML_SetUnknownEncodingHandler(
        parser: Ptr,
        handler: Option<unsafe extern "C" fn(Ptr, Str, *mut Encoding) -> i32>,
        arg: Ptr,
    );
    pub fn XML_SetNotationDeclHandler(
        parser: Ptr,
        decl: Option<unsafe extern "C" fn(Ptr, Str, Str, Str, Str)>,
    );
    pub fn XML_SetAttlistDeclHandler(
        parser: Ptr,
        decl: Option<unsafe extern "C" fn(Ptr, Str, Str, Str, Str, i32)>,
    );
    pub fn XML_SetEntityDeclHandler(
        parser: Ptr,
        decl: Option<unsafe extern "C" fn(Ptr, Str, i32, Str, i32, Str, Str, Str, Str)>,
    );
    pub fn XML_SetElementDeclHandler(
        parser: Ptr,
        decl: Option<unsafe extern "C" fn(Ptr, Str, *mut Model)>,
    );
    pub fn XML_SetExternalEntityRefHandler(
        parser: Ptr,
        handler: Option<unsafe extern "C" fn(Ptr, Str, Str, Str, Str) -> i32>,
    );
    pub fn XML_SetExternalEntityRefHandlerArg(parser: Ptr, arg: Ptr);
    pub fn XML_SetDefaultHandler(parser: Ptr, handler: unsafe extern "C" fn(Ptr, Str, i32));
    pub fn XML_SetDefaultHandlerExpand(
        parser: Ptr,
        handler: Option<unsafe extern "C" fn(Ptr, Str, i32)>,
    );
}
