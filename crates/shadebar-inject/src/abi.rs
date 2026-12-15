//! 手写 WinRT / XAML 诊断 ABI 定义（windows 0.58 无 XAML 绑定）。
//! 方法顺序严格对应 Windows SDK cppwinrt ABI vtable；未使用槽位用占位方法保持布局。
#![allow(non_snake_case, dead_code)]

use windows::core::{IInspectable, IUnknown, Result};
use windows_core::{GUID, HRESULT, IUnknownImpl, IUnknown_Vtbl};

// 本地 shim：windows-interface 0.58 生成的 WinRT 接口基表需要裸名
// IInspectable_Vtbl / IInspectable_Impl；这里的调用侧接口从不实例化该表。
#[repr(C)]
pub struct IInspectable_Vtbl {
    pub base: IUnknown_Vtbl,
    pub GetIids: unsafe extern "system" fn(*mut core::ffi::c_void, *mut u32, *mut *mut GUID) -> HRESULT,
    pub GetRuntimeClassName: unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT,
    pub GetTrustLevel: unsafe extern "system" fn(*mut core::ffi::c_void, *mut i32) -> HRESULT,
}

unsafe extern "system" fn stub_get_iids(_: *mut core::ffi::c_void, _: *mut u32, _: *mut *mut GUID) -> HRESULT { HRESULT(0) }
unsafe extern "system" fn stub_class_name(_: *mut core::ffi::c_void, _: *mut *mut core::ffi::c_void) -> HRESULT { HRESULT(0) }
unsafe extern "system" fn stub_trust(_: *mut core::ffi::c_void, _: *mut i32) -> HRESULT { HRESULT(0) }

impl IInspectable_Vtbl {
    pub fn matches(iid: &GUID) -> bool {
        *iid == <IInspectable as windows_core::Interface>::IID
    }

    pub const fn new<Identity: IUnknownImpl, const OFFSET: isize>() -> Self {
        Self {
            base: IUnknown_Vtbl::new::<Identity, OFFSET>(),
            GetIids: stub_get_iids,
            GetRuntimeClassName: stub_class_name,
            GetTrustLevel: stub_trust,
        }
    }
}

#[allow(non_camel_case_types)]
pub trait IInspectable_Impl: IUnknownImpl {}
impl<T: IUnknownImpl> IInspectable_Impl for T {}

// ---------------------------------------------------------------- 结构体

pub type InstanceHandle = u64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SourceInfo {
    pub FileName: *mut u16,
    pub LineNumber: u32,
    pub ColumnNumber: u32,
    pub CharPosition: u32,
    pub Hash: *mut u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ParentChildRelation {
    pub Parent: u64,
    pub Child: u64,
    pub ChildIndex: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VisualElement {
    pub Handle: u64,
    pub SrcInfo: SourceInfo,
    pub Type: *mut u16,
    pub Name: *mut u16,
    pub NumChildren: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PropertyChainSource {
    pub Handle: u64,
    pub TargetType: *mut u16,
    pub Name: *mut u16,
    pub Source: i32,
    pub SrcInfo: SourceInfo,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PropertyChainValue {
    pub Index: u32,
    pub Type: *mut u16,
    pub DeclaringType: *mut u16,
    pub ValueType: *mut u16,
    pub ItemType: *mut u16,
    pub Value: *mut u16,
    pub Overridden: i32,
    pub MetadataBits: i64,
    pub PropertyName: *mut u16,
    pub PropertyChainIndex: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub X: f32,
    pub Y: f32,
    pub Width: f32,
    pub Height: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub X: f32,
    pub Y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub Width: f32,
    pub Height: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub A: u8,
    pub R: u8,
    pub G: u8,
    pub B: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thickness {
    pub Left: f64,
    pub Top: f64,
    pub Right: f64,
    pub Bottom: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CornerRadius {
    pub TopLeft: f64,
    pub TopRight: f64,
    pub BottomRight: f64,
    pub BottomLeft: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Duration {
    pub TimeSpan: i64,
    pub Type: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RepeatBehavior {
    pub Count: f64,
    pub Duration: i64,
    pub Type: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub const MUT_ADD: i32 = 0;
pub const MUT_REMOVE: i32 = 1;

pub const VISIBLE: i32 = 0;
pub const COLLAPSED: i32 = 1;

pub const ALIGN_STRETCH: i32 = 3;
pub const DURATION_TIMESPAN: i32 = 1;
pub const EASING_EASE_OUT: i32 = 0;
pub const REPEAT_COUNT: i32 = 0;

#[windows::core::interface("AA7A8931-80E4-4FEC-8F3B-553F87B4966E")]
pub unsafe trait IVisualTreeServiceCallback: IUnknown {
    pub fn OnVisualTreeChange(&self, relation: ParentChildRelation, element: VisualElement, mutation: i32) -> Result<()>;
}

#[windows::core::interface("BAD9EB88-AE77-4397-B948-5FA2DB0A19EA")]
pub unsafe trait IVisualTreeServiceCallback2: IVisualTreeServiceCallback {
    pub fn OnElementStateChanged(&self, element: u64, state: i32, context: *const u16) -> Result<()>;
}

#[windows::core::interface("A593B11A-D17F-48BB-8F66-83910731C8A5")]
pub unsafe trait IVisualTreeService: IUnknown {
    pub fn AdviseVisualTreeChange(&self, callback: *mut core::ffi::c_void) -> Result<()>;
    pub fn UnadviseVisualTreeChange(&self, callback: *mut core::ffi::c_void) -> Result<()>;
    pub fn GetEnums(&self, count: *mut u32, enums: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn CreateInstance(&self, type_name: *mut u16, value: *mut u16, out_handle: *mut u64) -> Result<()>;
    pub fn GetPropertyValuesChain(&self, handle: u64, source_count: *mut u32, sources: *mut *mut PropertyChainSource, property_count: *mut u32, props: *mut *mut PropertyChainValue) -> Result<()>;
    pub fn SetProperty(&self, handle: u64, value: u64, property_index: u32) -> Result<()>;
    pub fn ClearProperty(&self, handle: u64, property_index: u32) -> Result<()>;
    pub fn GetCollectionCount(&self, handle: u64, size: *mut u32) -> Result<()>;
    pub fn GetCollectionElements(&self, handle: u64, start: u32, count: *mut u32, values: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn AddChild(&self, parent: u64, child: u64, index: u32) -> Result<()>;
    pub fn RemoveChild(&self, parent: u64, index: u32) -> Result<()>;
    pub fn ClearChildren(&self, parent: u64) -> Result<()>;
}

#[windows::core::interface("130F5136-EC43-4F61-89C7-9801A36D2E95")]
pub unsafe trait IVisualTreeService2: IVisualTreeService {
    pub fn slot0(&self) -> Result<()>;
    pub fn slot1(&self) -> Result<()>;
    pub fn slot2(&self) -> Result<()>;
    pub fn slot3(&self) -> Result<()>;
}

#[windows::core::interface("0E79C6E0-85A0-4BE8-B41A-655CF1FD19BD")]
pub unsafe trait IVisualTreeService3: IVisualTreeService2 {
    pub fn slot0(&self) -> Result<()>;
    pub fn slot1(&self) -> Result<()>;
    pub fn slot2(&self) -> Result<()>;
    pub fn slot3(&self) -> Result<()>;
}

#[windows::core::interface("18C9E2B6-3F43-4116-9F2B-FF935D7770D2")]
pub unsafe trait IXamlDiagnostics: IUnknown {
    pub fn GetDispatcher(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetUiLayer(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetApplication(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetIInspectableFromHandle(&self, handle: u64, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetHandleFromIInspectable(&self, insp: *mut core::ffi::c_void, out: *mut u64) -> Result<()>;
    pub fn HitTest(&self, rect: WinRect, count: *mut u32, handles: *mut *mut u64) -> Result<()>;
    pub fn RegisterInstance(&self, insp: *mut core::ffi::c_void, out: *mut u64) -> Result<()>;
    pub fn GetInitializationData(&self, out: *mut *mut u16) -> Result<()>;
}

#[windows::core::interface("45883D16-27BF-4BC1-AC26-94C1601F3A49")]
pub unsafe trait IDependencyPropertyChangedCallback: IUnknown {
    pub fn Invoke(&self, sender: *mut core::ffi::c_void, dp: *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("1115B13C-25D2-480B-89DC-EB3DCBD6B7FA")]
pub unsafe trait ISizeChangedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut core::ffi::c_void, args: *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("E4385929-C004-4BCF-8970-359486E39F88")]
pub unsafe trait IPointerEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut core::ffi::c_void, args: *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("D1F276C4-98D8-4636-BF49-EB79707548E9")]
pub unsafe trait IDispatchedHandler: IUnknown {
    pub fn Invoke(&self) -> Result<()>;
}

#[windows::core::interface("5C526665-F60E-4912-AF59-5FE0680F089D")]
pub unsafe trait IDependencyObject: IInspectable {}

#[windows::core::interface("29FED85D-3D22-43A1-ADD0-17027C08B212")]
pub unsafe trait IDependencyObject2: IInspectable {
    pub fn RegisterPropertyChangedCallback(&self, dp: *mut core::ffi::c_void, callback: *mut core::ffi::c_void, token: *mut i64) -> Result<()>;
    pub fn UnregisterPropertyChangedCallback(&self, dp: *mut core::ffi::c_void, token: i64) -> Result<()>;
}

#[windows::core::interface("A391D09B-4A99-4B7C-9D8D-6FA5D01F6FBF")]
pub unsafe trait IFrameworkElement: IInspectable {
    pub fn slot0(&self) -> Result<()>;
    pub fn slot1(&self) -> Result<()>;
    pub fn slot2(&self) -> Result<()>;
    pub fn slot3(&self) -> Result<()>;
    pub fn slot4(&self) -> Result<()>;
    pub fn slot5(&self) -> Result<()>;
    pub fn slot6(&self) -> Result<()>;
    pub fn get_ActualWidth(&self, out: *mut f64) -> Result<()>;
    pub fn get_ActualHeight(&self, out: *mut f64) -> Result<()>;
    pub fn get_Width(&self, out: *mut f64) -> Result<()>;
    pub fn put_Width(&self, v: f64) -> Result<()>;
    pub fn get_Height(&self, out: *mut f64) -> Result<()>;
    pub fn put_Height(&self, v: f64) -> Result<()>;
    pub fn get_MinWidth(&self, out: *mut f64) -> Result<()>;
    pub fn put_MinWidth(&self, v: f64) -> Result<()>;
    pub fn get_MaxWidth(&self, out: *mut f64) -> Result<()>;
    pub fn put_MaxWidth(&self, v: f64) -> Result<()>;
    pub fn get_MinHeight(&self, out: *mut f64) -> Result<()>;
    pub fn put_MinHeight(&self, v: f64) -> Result<()>;
    pub fn get_MaxHeight(&self, out: *mut f64) -> Result<()>;
    pub fn put_MaxHeight(&self, v: f64) -> Result<()>;
    pub fn get_HorizontalAlignment(&self, out: *mut i32) -> Result<()>;
    pub fn put_HorizontalAlignment(&self, v: i32) -> Result<()>;
    pub fn get_VerticalAlignment(&self, out: *mut i32) -> Result<()>;
    pub fn put_VerticalAlignment(&self, v: i32) -> Result<()>;
    pub fn get_Margin(&self, out: *mut Thickness) -> Result<()>;
    pub fn put_Margin(&self, v: Thickness) -> Result<()>;
    pub fn slot27(&self) -> Result<()>;
    pub fn slot28(&self) -> Result<()>;
    pub fn slot29(&self) -> Result<()>;
    pub fn slot30(&self) -> Result<()>;
    pub fn slot31(&self) -> Result<()>;
    pub fn slot32(&self) -> Result<()>;
    pub fn slot33(&self) -> Result<()>;
    pub fn slot34(&self) -> Result<()>;
    pub fn slot35(&self) -> Result<()>;
    pub fn slot36(&self) -> Result<()>;
    pub fn slot37(&self) -> Result<()>;
    pub fn slot38(&self) -> Result<()>;
    pub fn slot39(&self) -> Result<()>;
    pub fn slot40(&self) -> Result<()>;
    pub fn add_SizeChanged(&self, handler: *mut core::ffi::c_void, token: *mut i64) -> Result<()>;
    pub fn remove_SizeChanged(&self, token: i64) -> Result<()>;
    pub fn slot43(&self) -> Result<()>;
    pub fn slot44(&self) -> Result<()>;
    pub fn slot45(&self) -> Result<()>;
    pub fn slot46(&self) -> Result<()>;
}

#[windows::core::interface("676D0BE9-B65C-41C6-BA40-58CF87F201C1")]
pub unsafe trait IUIElement: IInspectable {
    pub fn slot0(&self) -> Result<()>;
    pub fn slot1(&self) -> Result<()>;
    pub fn slot2(&self) -> Result<()>;
    pub fn get_Opacity(&self, out: *mut f64) -> Result<()>;
    pub fn put_Opacity(&self, v: f64) -> Result<()>;
    pub fn slot5(&self) -> Result<()>;
    pub fn slot6(&self) -> Result<()>;
    pub fn slot7(&self) -> Result<()>;
    pub fn slot8(&self) -> Result<()>;
    pub fn slot9(&self) -> Result<()>;
    pub fn slot10(&self) -> Result<()>;
    pub fn slot11(&self) -> Result<()>;
    pub fn slot12(&self) -> Result<()>;
    pub fn slot13(&self) -> Result<()>;
    pub fn put_IsHitTestVisible(&self, v: bool) -> Result<()>;
    pub fn get_Visibility(&self, out: *mut i32) -> Result<()>;
    pub fn put_Visibility(&self, v: i32) -> Result<()>;
    pub fn slot17(&self) -> Result<()>;
    pub fn slot18(&self) -> Result<()>;
    pub fn slot19(&self) -> Result<()>;
    pub fn slot20(&self) -> Result<()>;
    pub fn slot21(&self) -> Result<()>;
    pub fn slot22(&self) -> Result<()>;
    pub fn slot23(&self) -> Result<()>;
    pub fn slot24(&self) -> Result<()>;
    pub fn slot25(&self) -> Result<()>;
    pub fn slot26(&self) -> Result<()>;
    pub fn slot27(&self) -> Result<()>;
    pub fn slot28(&self) -> Result<()>;
    pub fn slot29(&self) -> Result<()>;
    pub fn slot30(&self) -> Result<()>;
    pub fn slot31(&self) -> Result<()>;
    pub fn slot32(&self) -> Result<()>;
    pub fn slot33(&self) -> Result<()>;
    pub fn slot34(&self) -> Result<()>;
    pub fn slot35(&self) -> Result<()>;
    pub fn slot36(&self) -> Result<()>;
    pub fn slot37(&self) -> Result<()>;
    pub fn slot38(&self) -> Result<()>;
    pub fn slot39(&self) -> Result<()>;
    pub fn slot40(&self) -> Result<()>;
    pub fn slot41(&self) -> Result<()>;
    pub fn slot42(&self) -> Result<()>;
    pub fn slot43(&self) -> Result<()>;
    pub fn slot44(&self) -> Result<()>;
    pub fn slot45(&self) -> Result<()>;
    pub fn slot46(&self) -> Result<()>;
    pub fn slot47(&self) -> Result<()>;
    pub fn slot48(&self) -> Result<()>;
    pub fn slot49(&self) -> Result<()>;
    pub fn slot50(&self) -> Result<()>;
    pub fn slot51(&self) -> Result<()>;
    pub fn slot52(&self) -> Result<()>;
    pub fn slot53(&self) -> Result<()>;
    pub fn slot54(&self) -> Result<()>;
    pub fn slot55(&self) -> Result<()>;
    pub fn slot56(&self) -> Result<()>;
    pub fn add_PointerEntered(&self, handler: *mut core::ffi::c_void, token: *mut i64) -> Result<()>;
    pub fn remove_PointerEntered(&self, token: i64) -> Result<()>;
    pub fn add_PointerExited(&self, handler: *mut core::ffi::c_void, token: *mut i64) -> Result<()>;
    pub fn remove_PointerExited(&self, token: i64) -> Result<()>;
    pub fn slot61(&self) -> Result<()>;
    pub fn slot62(&self) -> Result<()>;
    pub fn slot63(&self) -> Result<()>;
    pub fn slot64(&self) -> Result<()>;
    pub fn slot65(&self) -> Result<()>;
    pub fn slot66(&self) -> Result<()>;
    pub fn slot67(&self) -> Result<()>;
    pub fn slot68(&self) -> Result<()>;
    pub fn slot69(&self) -> Result<()>;
    pub fn slot70(&self) -> Result<()>;
    pub fn slot71(&self) -> Result<()>;
    pub fn slot72(&self) -> Result<()>;
    pub fn slot73(&self) -> Result<()>;
    pub fn slot74(&self) -> Result<()>;
    pub fn slot75(&self) -> Result<()>;
    pub fn slot76(&self) -> Result<()>;
    pub fn slot77(&self) -> Result<()>;
    pub fn slot78(&self) -> Result<()>;
    pub fn slot79(&self) -> Result<()>;
    pub fn slot80(&self) -> Result<()>;
    pub fn slot81(&self) -> Result<()>;
    pub fn slot82(&self) -> Result<()>;
    pub fn slot83(&self) -> Result<()>;
    pub fn slot84(&self) -> Result<()>;
    pub fn slot85(&self) -> Result<()>;
    pub fn slot86(&self) -> Result<()>;
    pub fn slot87(&self) -> Result<()>;
    pub fn slot88(&self) -> Result<()>;
    pub fn slot89(&self) -> Result<()>;
    pub fn slot90(&self) -> Result<()>;
    pub fn slot91(&self) -> Result<()>;
    pub fn TransformToVisual(&self, relative_to: *mut core::ffi::c_void, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn slot93(&self) -> Result<()>;
    pub fn slot94(&self) -> Result<()>;
    pub fn slot95(&self) -> Result<()>;
}

#[windows::core::interface("D5312E60-5CC1-42A1-920C-1AF46BE2F986")]
pub unsafe trait ISizeChangedEventArgs: IInspectable {
    pub fn get_PreviousSize(&self, out: *mut Size) -> Result<()>;
    pub fn get_NewSize(&self, out: *mut Size) -> Result<()>;
}

#[windows::core::interface("797C4539-45BD-4633-A044-BFB02EF5170F")]
pub unsafe trait IBorder: IInspectable {
    pub fn get_BorderBrush(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_BorderBrush(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_BorderThickness(&self, out: *mut Thickness) -> Result<()>;
    pub fn put_BorderThickness(&self, v: Thickness) -> Result<()>;
    pub fn get_Background(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_Background(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_CornerRadius(&self, out: *mut CornerRadius) -> Result<()>;
    pub fn put_CornerRadius(&self, v: CornerRadius) -> Result<()>;
    pub fn get_Padding(&self, out: *mut Thickness) -> Result<()>;
    pub fn put_Padding(&self, v: Thickness) -> Result<()>;
    pub fn get_Child(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_Child(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_ChildTransitions(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_ChildTransitions(&self, v: *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("B81D1639-E911-4FD7-A4C4-B9C7F008B7FC")]
pub unsafe trait IBorderStatics: IInspectable {
    pub fn get_BorderBrushProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_BorderThicknessProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_BackgroundProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_CornerRadiusProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_PaddingProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_ChildTransitionsProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("64FE2E9F-F951-42B6-A9CE-BB179AF11595")]
pub unsafe trait IGridStatics: IInspectable {
    pub fn get_RowProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetRow(&self, obj: *mut core::ffi::c_void, out: *mut i32) -> Result<()>;
    pub fn SetRow(&self, obj: *mut core::ffi::c_void, v: i32) -> Result<()>;
    pub fn get_ColumnProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetColumn(&self, obj: *mut core::ffi::c_void, out: *mut i32) -> Result<()>;
    pub fn SetColumn(&self, obj: *mut core::ffi::c_void, v: i32) -> Result<()>;
    pub fn get_RowSpanProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetRowSpan(&self, obj: *mut core::ffi::c_void, out: *mut i32) -> Result<()>;
    pub fn SetRowSpan(&self, obj: *mut core::ffi::c_void, v: i32) -> Result<()>;
    pub fn get_ColumnSpanProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetColumnSpan(&self, obj: *mut core::ffi::c_void, out: *mut i32) -> Result<()>;
    pub fn SetColumnSpan(&self, obj: *mut core::ffi::c_void, v: i32) -> Result<()>;
}

#[windows::core::interface("A50A4BBD-8361-469C-90DA-E9A40C7474DF")]
pub unsafe trait IPanel: IInspectable {
    pub fn get_Children(&self, out: *mut *mut IVectorUIElement) -> Result<()>;
    pub fn get_Background(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_Background(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_IsItemsHost(&self, out: *mut bool) -> Result<()>;
    pub fn get_ChildrenTransitions(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_ChildrenTransitions(&self, v: *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("00000001-0000-0000-0000-000000000001")]
pub unsafe trait IVectorUIElement: IInspectable {
    pub fn GetAt(&self, index: u32, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_Size(&self, out: *mut u32) -> Result<()>;
    pub fn GetView(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn IndexOf(&self, item: *mut core::ffi::c_void, index: *mut u32, found: *mut bool) -> Result<()>;
    pub fn SetAt(&self, index: u32, item: *mut core::ffi::c_void) -> Result<()>;
    pub fn InsertAt(&self, index: u32, item: *mut core::ffi::c_void) -> Result<()>;
    pub fn RemoveAt(&self, index: u32) -> Result<()>;
    pub fn Append(&self, item: *mut core::ffi::c_void) -> Result<()>;
    pub fn RemoveAtEnd(&self) -> Result<()>;
    pub fn Clear(&self) -> Result<()>;
    pub fn GetMany(&self, start: u32, capacity: u32, items: *mut *mut core::ffi::c_void, actual: *mut u32) -> Result<()>;
    pub fn ReplaceAll(&self, count: u32, items: *mut *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("00000001-0000-0000-0000-000000000002")]
pub unsafe trait IVectorTimeline: IInspectable {
    pub fn GetAt(&self, index: u32, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_Size(&self, out: *mut u32) -> Result<()>;
    pub fn GetView(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn IndexOf(&self, item: *mut core::ffi::c_void, index: *mut u32, found: *mut bool) -> Result<()>;
    pub fn SetAt(&self, index: u32, item: *mut core::ffi::c_void) -> Result<()>;
    pub fn InsertAt(&self, index: u32, item: *mut core::ffi::c_void) -> Result<()>;
    pub fn RemoveAt(&self, index: u32) -> Result<()>;
    pub fn Append(&self, item: *mut core::ffi::c_void) -> Result<()>;
    pub fn RemoveAtEnd(&self) -> Result<()>;
    pub fn Clear(&self) -> Result<()>;
    pub fn GetMany(&self, start: u32, capacity: u32, items: *mut *mut core::ffi::c_void, actual: *mut u32) -> Result<()>;
    pub fn ReplaceAll(&self, count: u32, items: *mut *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("DA628F0A-9752-49E2-BDE2-49ECCAB9194D")]
pub unsafe trait IPointerRoutedEventArgs: IInspectable {
    pub fn get_Pointer(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn get_KeyModifiers(&self, out: *mut u32) -> Result<()>;
    pub fn get_Handled(&self, out: *mut bool) -> Result<()>;
    pub fn put_Handled(&self, v: bool) -> Result<()>;
    pub fn GetCurrentPoint(&self, relative_to: *mut core::ffi::c_void, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetIntermediatePoints(&self, relative_to: *mut core::ffi::c_void, out: *mut *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("8806A321-1E06-422C-A1CC-01696559E021")]
pub unsafe trait IBrush: IInspectable {
    pub fn get_Opacity(&self, out: *mut f64) -> Result<()>;
    pub fn put_Opacity(&self, v: f64) -> Result<()>;
    pub fn get_Transform(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_Transform(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_RelativeTransform(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_RelativeTransform(&self, v: *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("9D850850-66F3-48DF-9A8F-824BD5E070AF")]
pub unsafe trait ISolidColorBrush: IInspectable {
    pub fn get_Color(&self, out: *mut Color) -> Result<()>;
    pub fn put_Color(&self, v: Color) -> Result<()>;
}

#[windows::core::interface("A06798B7-A2EC-415F-ADE2-EADE9333F2C7")]
pub unsafe trait IGeneralTransform: IInspectable {
    pub fn get_Inverse(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn TransformPoint(&self, point: Point, out: *mut Point) -> Result<()>;
    pub fn TryTransform(&self, point: Point, out: *mut Point, ok: *mut bool) -> Result<()>;
    pub fn TransformBounds(&self, rect: Rect, out: *mut Rect) -> Result<()>;
}

#[windows::core::interface("4DF74078-BFD6-4ED1-9682-D2FD8BF2FE6F")]
pub unsafe trait ITransform: IInspectable {
}

#[windows::core::interface("7E9F3D59-0F07-4BC9-977D-03763FF8154F")]
pub unsafe trait IDoubleAnimation: IInspectable {
    pub fn get_From(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_From(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_To(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_To(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_By(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_By(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_EasingFunction(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_EasingFunction(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_EnableDependentAnimation(&self, out: *mut bool) -> Result<()>;
    pub fn put_EnableDependentAnimation(&self, v: bool) -> Result<()>;
}

#[windows::core::interface("0BC465DC-BE4D-4D0D-9549-2208B715F40D")]
pub unsafe trait ITimeline: IInspectable {
    pub fn get_AutoReverse(&self, out: *mut bool) -> Result<()>;
    pub fn put_AutoReverse(&self, v: bool) -> Result<()>;
    pub fn get_BeginTime(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn put_BeginTime(&self, v: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_Duration(&self, out: *mut Duration) -> Result<()>;
    pub fn put_Duration(&self, v: Duration) -> Result<()>;
    pub fn get_SpeedRatio(&self, out: *mut f64) -> Result<()>;
    pub fn put_SpeedRatio(&self, v: f64) -> Result<()>;
    pub fn get_FillBehavior(&self, out: *mut i32) -> Result<()>;
    pub fn put_FillBehavior(&self, v: i32) -> Result<()>;
    pub fn get_RepeatBehavior(&self, out: *mut RepeatBehavior) -> Result<()>;
    pub fn put_RepeatBehavior(&self, v: RepeatBehavior) -> Result<()>;
    pub fn add_Completed(&self, handler: *mut core::ffi::c_void, token: *mut i64) -> Result<()>;
    pub fn remove_Completed(&self, token: i64) -> Result<()>;
}

#[windows::core::interface("D45C1E6E-3594-460E-981A-32271BD3AA06")]
pub unsafe trait IStoryboard: IInspectable {
    pub fn get_Children(&self, out: *mut *mut IVectorTimeline) -> Result<()>;
    pub fn Seek(&self, offset: i64) -> Result<()>;
    pub fn Stop(&self) -> Result<()>;
    pub fn Begin(&self) -> Result<()>;
    pub fn Pause(&self) -> Result<()>;
    pub fn Resume(&self) -> Result<()>;
    pub fn GetCurrentState(&self, out: *mut i32) -> Result<()>;
    pub fn GetCurrentTime(&self, out: *mut i64) -> Result<()>;
    pub fn SeekAlignedToLastTick(&self, offset: i64) -> Result<()>;
    pub fn SkipToFill(&self) -> Result<()>;
}

#[windows::core::interface("D82F07D8-73D5-4379-BD48-7E05184A8BAD")]
pub unsafe trait IStoryboardStatics: IInspectable {
    pub fn get_TargetPropertyProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetTargetProperty(&self, timeline: *mut core::ffi::c_void, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn SetTargetProperty(&self, timeline: *mut core::ffi::c_void, path: *mut core::ffi::c_void) -> Result<()>;
    pub fn get_TargetNameProperty(&self, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn GetTargetName(&self, timeline: *mut core::ffi::c_void, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn SetTargetName(&self, timeline: *mut core::ffi::c_void, name: *mut core::ffi::c_void) -> Result<()>;
    pub fn SetTarget(&self, timeline: *mut core::ffi::c_void, target: *mut core::ffi::c_void) -> Result<()>;
}

#[windows::core::interface("C108383F-2C02-4151-8ECD-68DDAA3F0D9B")]
pub unsafe trait IEasingFunctionBase: IInspectable {
    pub fn get_EasingMode(&self, out: *mut i32) -> Result<()>;
    pub fn put_EasingMode(&self, v: i32) -> Result<()>;
    pub fn Ease(&self, normalized_time: f64, out: *mut f64) -> Result<()>;
}

#[windows::core::interface("60DB2FA8-B705-4FDE-A7D6-EBBB1891D39E")]
pub unsafe trait ICoreDispatcher: IInspectable {
    pub fn get_HasThreadAccess(&self, out: *mut bool) -> Result<()>;
    pub fn ProcessEvents(&self, priority: i32) -> Result<()>;
    pub fn RunAsync(&self, priority: i32, handler: *mut core::ffi::c_void, out: *mut *mut core::ffi::c_void) -> Result<()>;
    pub fn RunIdleAsync(&self, handler: *mut core::ffi::c_void, out: *mut *mut core::ffi::c_void) -> Result<()>;
}

