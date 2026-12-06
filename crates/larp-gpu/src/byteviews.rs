//! Buffer shader resource views by byte offset.
//!
//! `ID3D12Device::CreateShaderResourceView` places a buffer view by element
//! and, on Microsoft's runtime, takes none that ends past the buffer's
//! first 4 GiB: it removes the device (DXGI_ERROR_INVALID_CALL), with or
//! without the debug layer, for raw, typed and structured views alike
//! (measured on D3D12Core 10.0.26100.9278 and on the Agility SDK's
//! 1.620.2; a raw view ending at byte
//! 0xFFFFFFC0 is taken, one ending at 0xFFFFFFF0 is not; unordered access
//! views are not held to it; vkd3d-proton takes any). A view inside a
//! host copy longer than 4 GiB needs a byte offset; the buffers of pieces
//! (`crate::pieces`) are far shorter.
//!
//! `ID3D12Device15::TryCreateShaderResourceView` with
//! `D3D12_SRV_DIMENSION_BUFFER_BYTE_OFFSET` places the view by a 64-bit
//! byte offset and size (Microsoft's `D3D12RevisedCreateViews.md`), is
//! taken anywhere in the buffer, and answers a view it refuses with an
//! error in place of the removal. It needs the Agility SDK's runtime
//! (`apps/larp` names it to the loader) and a driver that reports
//! `D3D12_OPTIONS22.CreateByteOffsetViewsSupported`. Where the device has
//! it every buffer view is made that way; where it has not (vkd3d-proton),
//! by element as before.
//!
//! `LARP_BYTE_VIEWS=0` makes every buffer view by element, as on a device
//! without them, so a device removal that goes with this path can be told
//! from one that does not (a view ending past 4 GiB is then refused again).

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// `ID3D12Device15`.
const DEVICE15: GUID = GUID::from_u128(0x76cff76f_1e9b_4450_8cdc_34f1af788e5b);
/// `D3D12_FEATURE_D3D12_OPTIONS22`.
const OPTIONS22: D3D12_FEATURE = D3D12_FEATURE(65);
/// `D3D12_SRV_DIMENSION_BUFFER_BYTE_OFFSET`.
const BYTE_OFFSET: D3D12_SRV_DIMENSION = D3D12_SRV_DIMENSION(12);

/// `D3D12_SHADER_RESOURCE_VIEW_DESC` with its `D3D12_BUFFER_SRV_BYTE_OFFSET`.
#[repr(C)]
struct Desc {
    format: DXGI_FORMAT,
    dimension: D3D12_SRV_DIMENSION,
    mapping: u32,
    offset: u64,
    size: u64,
    stride: u32,
    flags: D3D12_BUFFER_SRV_FLAGS,
}
const _: () = assert!(size_of::<Desc>() == size_of::<D3D12_SHADER_RESOURCE_VIEW_DESC>());

type TryCreate =
    unsafe extern "system" fn(*mut c_void, *mut c_void, *const Desc, D3D12_CPU_DESCRIPTOR_HANDLE) -> HRESULT;

/// The device as `ID3D12Device15`, with its `TryCreateShaderResourceView`.
struct ByOffset {
    device: IUnknown,
    create: TryCreate,
}
// SAFETY: a D3D12 device is free-threaded.
unsafe impl Send for ByOffset {}
// SAFETY: as above.
unsafe impl Sync for ByOffset {}

/// Asked of the host device once, and said.
fn by_offset(device: &ID3D12Device) -> Option<&'static ByOffset> {
    static BY_OFFSET: OnceLock<Option<ByOffset>> = OnceLock::new();
    BY_OFFSET
        .get_or_init(|| {
            if std::env::var("LARP_BYTE_VIEWS").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
                tracing::info!(
                    "buffer views by byte offset: off (LARP_BYTE_VIEWS=0), every buffer view is made by element"
                );
                return None;
            }
            // `D3D12_FEATURE_DATA_D3D12_OPTIONS22`: BOOL ShaderExecutionReorderingActuallyReorders,
            // BOOL CreateByteOffsetViewsSupported, UINT Max1DDispatchSize, UINT Max1DDispatchMeshSize.
            let mut options = [0i32; 4];
            // SAFETY: writes `options` of the given size.
            let asked =
                unsafe { device.CheckFeatureSupport(OPTIONS22, options.as_mut_ptr().cast(), size_of_val(&options) as u32) };
            let supported = asked.is_ok() && options[1] != 0;
            let mut raw: *mut c_void = std::ptr::null_mut();
            // SAFETY: a live device; `raw` takes a reference of its own.
            let device15 = unsafe { device.query(&DEVICE15, &mut raw) }
                .ok()
                .ok()
                .filter(|()| !raw.is_null())
                // SAFETY: the reference `query` gave.
                .map(|()| unsafe { IUnknown::from_raw(raw) });
            tracing::info!(
                device15 = device15.is_some(),
                asked = ?asked.as_ref().err(),
                supported,
                "buffer views by byte offset (ID3D12Device15, D3D12_OPTIONS22): without them a view ending past a \
                 buffer's first 4 GiB is refused by Microsoft's runtime, which removes the device"
            );
            let device = device15.filter(|_| supported)?;
            // `ID3D12Device15` adds RegisterTrimNotificationCallback,
            // UnregisterTrimNotificationCallback and then
            // TryCreateShaderResourceView to `ID3D12Device14`'s methods.
            let index = size_of::<ID3D12Device14_Vtbl>() / size_of::<usize>() + 2;
            // SAFETY: a COM object's first word is its table of methods,
            // which for this interface has more than `index` entries.
            let create = unsafe { *(*device.as_raw().cast::<*const TryCreate>()).add(index) };
            Some(ByOffset { device, create })
        })
        .as_ref()
}

/// Whether the host device makes buffer views by byte offset
/// (`D3D12_OPTIONS22.CreateByteOffsetViewsSupported` with
/// `ID3D12Device15`; [`by_offset`]).
pub(crate) fn supported(device: &ID3D12Device) -> bool {
    by_offset(device).is_some()
}

/// The buffer view `desc` (dimension BUFFER) of `buffer` into the slot `at`
/// at `offset` bytes from the buffer's start, `element` bytes an element (4
/// for a raw view, the stride of a structured one, the format's size of a
/// typed one). False if the device has no byte-offset views or refused this
/// one (said once); the slot is then as it was.
///
/// A typed view the title begins off its host copy's element grid (its first
/// element at 20,960 bytes of a 12-byte element, say: 8 past one) cannot be
/// made by element at all; by byte offset it reads the title's bytes at the
/// console's exact offset, which is what the console's view reads. The
/// runtime asks a 12-byte format's offset to be 4-byte aligned (the format's
/// channel size), which the title's views are.
pub(crate) fn srv_at(
    device: &ID3D12Device,
    buffer: &ID3D12Resource,
    desc: &D3D12_SHADER_RESOURCE_VIEW_DESC,
    offset: u64,
    element: u64,
    at: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> bool {
    let Some(by_offset) = by_offset(device).filter(|_| element > 0) else {
        return false;
    };
    create(by_offset, buffer, desc, offset, element, at)
}

/// The buffer view `desc` (dimension BUFFER) of `buffer` into the slot `at`:
/// by byte offset where the device has it, else by element. `element` is the
/// bytes of one of its elements (4 for a raw view, the stride of a
/// structured one, the format's size of a typed one). A view the runtime
/// refuses by byte offset leaves the slot as it was, said once.
pub(crate) fn srv(
    device: &ID3D12Device,
    buffer: &ID3D12Resource,
    desc: &D3D12_SHADER_RESOURCE_VIEW_DESC,
    element: u64,
    at: D3D12_CPU_DESCRIPTOR_HANDLE,
) {
    // SAFETY: the caller's view is a buffer's.
    let view = unsafe { desc.Anonymous.Buffer };
    if let Some(by_offset) = by_offset(device).filter(|_| element > 0) {
        let _ = create(by_offset, buffer, desc, view.FirstElement * element, element, at);
        return;
    }
    // SAFETY: a live buffer and a slot of a heap of ours.
    unsafe { device.CreateShaderResourceView(buffer, Some(desc), at) };
    crate::shows::wrote(at, Some(buffer), "as a buffer view");
}

/// The byte-offset view of [`srv_at`] and the aligned views of [`srv`], made
/// as `by_offset` takes it: the title's bytes from `offset` for `desc`'s
/// `NumElements` elements of `element` bytes, in `desc`'s format and flags.
fn create(
    by_offset: &ByOffset,
    buffer: &ID3D12Resource,
    desc: &D3D12_SHADER_RESOURCE_VIEW_DESC,
    offset: u64,
    element: u64,
    at: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> bool {
    // SAFETY: the caller's view is a buffer's.
    let view = unsafe { desc.Anonymous.Buffer };
    let by_bytes = Desc {
        format: desc.Format,
        dimension: BYTE_OFFSET,
        mapping: desc.Shader4ComponentMapping,
        offset,
        size: u64::from(view.NumElements) * element,
        stride: view.StructureByteStride,
        flags: view.Flags,
    };
    // SAFETY: the device's own method, a live buffer, a slot of a heap of ours.
    let made = unsafe { (by_offset.create)(by_offset.device.as_raw(), buffer.as_raw(), &by_bytes, at) };
    if made.is_ok() {
        crate::shows::wrote(at, Some(buffer), "as a buffer view");
        return true;
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        tracing::warn!(
            error = %windows::core::Error::from(made),
            format = desc.Format.0,
            offset = format_args!("{:#x}", by_bytes.offset),
            size = format_args!("{:#x}", by_bytes.size),
            stride = by_bytes.stride,
            flags = by_bytes.flags.0,
            "buffer view by byte offset: refused, its slot is left for its maker"
        );
    });
    false
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32G32B32_FLOAT;
    use windows::core::{Interface, s};

    use crate::descriptor;
    use crate::host::{self, Host};
    use crate::hostmem::Pool;

    /// Enough for the largest offset a gameplay log had (98,384) and three
    /// 12-byte elements; not a multiple of 12, so a view of its last
    /// element still begins off an element.
    const SOURCE_BYTES: u64 = 131_144;
    const OUTPUT_BYTES: u64 = 36;
    /// The offsets the `not on an element of its host copy` warnings named:
    /// 11888, 20656, 20960, 24064 and 98384, each 4 or 8 past a 12-byte
    /// element and 16-byte aligned, as the title's views are.
    const OFFSETS: [u64; 5] = [11_888, 20_656, 20_960, 24_064, 98_384];

    /// The Agility SDK runtime the test executable is built to use when
    /// `LARP_D3D12_AGILITY` is set (`crate::build.rs`): the two data
    /// exports the D3D12 loader reads, version 1.620.2 as `apps/larp`'s.
    #[unsafe(no_mangle)]
    #[used]
    static D3D12SDKVersion: u32 = 620;
    #[repr(transparent)]
    struct SdkPath(*const u8);
    // SAFETY: it points to a constant.
    unsafe impl Sync for SdkPath {}
    #[unsafe(no_mangle)]
    #[used]
    static D3D12SDKPath: SdkPath = SdkPath(c".\\D3D12\\".as_ptr().cast());

    const SHADER: &str = r#"
Buffer<float3> src : register(t0);
RWByteAddressBuffer dst : register(u0);
cbuffer Count : register(b0) { uint count; };

[numthreads(1, 1, 1)]
void main() {
    [unroll]
    for (uint i = 0; i < 3; ++i) {
        uint3 v = uint3(0, 0, 0);
        if (i < count) {
            float3 a = src[i];
            v = uint3(asuint(a.x), asuint(a.y), asuint(a.z));
        }
        dst.Store3(i * 12, v);
    }
}
"#;

    /// One value a view reads: a finite float whose bits differ by element.
    fn bits(case: usize, element: usize, component: usize) -> u32 {
        0x3f00_0000 | (((case * 37 + element * 3 + component) as u32) << 8)
    }

    /// A hardware device with the layer's view heap and one compute pass
    /// that reads a typed SRV and writes the nine dwords it read.
    struct Gpu {
        host: &'static Host,
        queue: ID3D12CommandQueue,
        fence: ID3D12Fence,
        sent: u64,
        views: Box<descriptor::Heap>,
        root: ID3D12RootSignature,
        pipeline: ID3D12PipelineState,
    }

    impl Gpu {
        fn new() -> Self {
            let host = host::host().expect("F3 hardware test needs a D3D12 device");
            println!(
                "D3D12 adapter: {}",
                host::wait_test_support::adapter_name(host)
            );
            assert!(
                super::supported(&host.device),
                "the RTX 5070 must report D3D12_OPTIONS22.CreateByteOffsetViewsSupported"
            );
            let range = D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 1,
                ..Default::default()
            };
            let params = [
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                            NumDescriptorRanges: 1,
                            pDescriptorRanges: &range,
                        },
                    },
                },
                host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
                host::root_param_constants(0, 1),
            ];
            let root = host::root_signature_from_params(&host.device, &params)
                .expect("typed SRV test root signature");
            let code = host::compile(SHADER, s!("main"), s!("cs_5_1"))
                .expect("compile the typed SRV test shader");
            // SAFETY: the root signature and bytecode live through creation.
            let pipeline = unsafe {
                host.device
                    .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                        pRootSignature: std::mem::transmute_copy(&root),
                        CS: D3D12_SHADER_BYTECODE {
                            pShaderBytecode: code.as_ptr().cast(),
                            BytecodeLength: code.len(),
                        },
                        ..Default::default()
                    })
            }
            .expect("typed SRV test pipeline");
            // SAFETY: plain object creation on the test's device.
            let queue = unsafe {
                host.device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                        ..Default::default()
                    })
                    .expect("typed SRV test queue")
            };
            // SAFETY: a plain fence.
            let fence = unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }
                .expect("typed SRV test fence");
            let views = descriptor::test_mirrored_view_heap();
            views.host().expect("shader-visible view heap");
            Self {
                host,
                queue,
                fence,
                sent: 0,
                views,
                root,
                pipeline,
            }
        }

        /// A mapped shared buffer holding a value at every offset a view
        /// reads, zero elsewhere: `None` for a fresh one's `case` values.
        fn source(&self) -> (ID3D12Resource, *mut u8) {
            let (buffer, data) = self
                .host
                .shared_buffer(Pool::Diagnostics, SOURCE_BYTES)
                .expect("typed SRV test source");
            // SAFETY: a mapped buffer of SOURCE_BYTES, ours on this thread.
            unsafe { std::ptr::write_bytes(data, 0, SOURCE_BYTES as usize) };
            (buffer, data)
        }

        /// Writes the values of `case` at the offsets `OFFSETS[..count]` (and
        /// a `view` offset if given) into a mapped source.
        fn fill(&self, data: *mut u8, case: usize, offsets: &[u64]) {
            for (i, &at) in offsets.iter().enumerate() {
                for element in 0..3 {
                    for component in 0..3 {
                        let bit = bits(case + i, element, component);
                        // SAFETY: inside the mapped SOURCE_BYTES; every offset
                        // is 4-byte aligned and leaves 36 bytes.
                        unsafe {
                            std::ptr::write_unaligned(
                                data.add(at as usize + (element * 3 + component) * 4)
                                    .cast::<u32>(),
                                bit,
                            )
                        };
                    }
                }
            }
        }

        /// Puts the typed SRV of `source` at `offset` bytes in the heap slot
        /// `slot`, by element where `by_element`, else by the exact byte.
        fn view(
            &self,
            slot: u32,
            source: &ID3D12Resource,
            offset: u64,
            count: u32,
            by_element: bool,
        ) -> bool {
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32G32B32_FLOAT,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        FirstElement: if by_element { offset / 12 } else { 0 },
                        NumElements: count,
                        StructureByteStride: 0,
                        Flags: D3D12_BUFFER_SRV_FLAG_NONE,
                    },
                },
            };
            let host_views = self.views.host().expect("shader-visible view heap");
            let at = host_views.cpu(slot);
            if by_element {
                super::srv(&self.host.device, source, &desc, 12, at);
                true
            } else {
                super::srv_at(&self.host.device, source, &desc, offset, 12, at)
            }
        }

        /// Records one dispatch of the pass with `slot` and `count`, reads
        /// `source` in `before`, and writes its nine dwords to `output`.
        fn record(
            &self,
            source: &ID3D12Resource,
            slot: u32,
            count: u32,
            before: D3D12_RESOURCE_STATES,
            output: &ID3D12Resource,
            readback: &ID3D12Resource,
        ) -> crate::host::HostList {
            let views = self.views.host().expect("shader-visible view heap");
            let commands = self.host.new_list().expect("typed SRV test list");
            // SAFETY: the list is open; every object it names lives through
            // its submission; the source is in `before` and the output is new.
            unsafe {
                let list = &commands.list;
                list.SetDescriptorHeaps(&[Some(views.heap.clone())]);
                list.SetComputeRootSignature(&self.root);
                list.SetPipelineState(&self.pipeline);
                list.SetComputeRootDescriptorTable(0, views.gpu_handle(slot));
                list.SetComputeRootUnorderedAccessView(1, output.GetGPUVirtualAddress());
                list.SetComputeRoot32BitConstant(2, count, 0);
                if before != D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE {
                    list.ResourceBarrier(&[host::transition(
                        source,
                        before,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    )]);
                }
                list.ResourceBarrier(&[host::transition(
                    output,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                )]);
                list.Dispatch(1, 1, 1);
                list.ResourceBarrier(&[host::transition(
                    output,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                list.CopyBufferRegion(readback, 0, output, 0, OUTPUT_BYTES);
            }
            commands.close();
            commands
        }

        /// Runs `commands` and signals the test's fence; the value to wait for.
        fn execute(&mut self, commands: &crate::host::HostList) -> u64 {
            self.sent += 1;
            // SAFETY: a closed list, a live queue and fence, and objects the
            // caller holds.
            unsafe {
                self.queue
                    .ExecuteCommandLists(&[Some(commands.list.cast().expect("list"))]);
                self.queue
                    .Signal(&self.fence, self.sent)
                    .expect("signal the test fence");
            }
            self.sent
        }

        fn wait(&self, value: u64) {
            let until = Instant::now() + Duration::from_secs(30);
            // SAFETY: a plain query of the test's fence.
            while unsafe { self.fence.GetCompletedValue() } < value {
                assert!(
                    Instant::now() < until,
                    "typed SRV test: the GPU did not finish"
                );
                std::thread::sleep(Duration::from_micros(200));
            }
            // SAFETY: a plain query of the live device.
            unsafe { self.host.device.GetDeviceRemovedReason() }
                .expect("typed SRV test: device removed");
        }

        /// The nine dwords a dispatch wrote.
        fn output(&self) -> ID3D12Resource {
            self.host
                .uav_buffer(Pool::Diagnostics, OUTPUT_BYTES)
                .expect("typed SRV test output")
        }

        fn readback(&self) -> ID3D12Resource {
            self.host
                .read_back_buffer(Pool::Diagnostics, OUTPUT_BYTES)
                .expect("typed SRV test readback")
        }

        fn read(&self, readback: &ID3D12Resource) -> [u32; 9] {
            let mut at = std::ptr::null_mut();
            let mut words = [0; 9];
            // SAFETY: the readback is a mapped read-back buffer of
            // OUTPUT_BYTES and its submission has finished.
            unsafe {
                readback
                    .Map(0, None, Some(&mut at))
                    .expect("map the readback");
                std::ptr::copy_nonoverlapping(at.cast::<u32>(), words.as_mut_ptr(), 9);
                readback.Unmap(0, None);
            }
            words
        }
    }

    fn expected(case: usize, count: u32) -> [u32; 9] {
        let mut want = [0; 9];
        for element in 0..count as usize {
            for component in 0..3 {
                want[element * 3 + component] = bits(case, element, component);
            }
        }
        want
    }

    /// One dispatch, then its nine dwords.
    fn read_once(
        gpu: &mut Gpu,
        source: &ID3D12Resource,
        count: u32,
        case: usize,
        slot: u32,
        before: D3D12_RESOURCE_STATES,
    ) -> [u32; 9] {
        let output = gpu.output();
        let readback = gpu.readback();
        let commands = gpu.record(source, slot, count, before, &output, &readback);
        let value = gpu.execute(&commands);
        gpu.wait(value);
        let got = gpu.read(&readback);
        assert_eq!(expected(case, count), got, "case {case}");
        got
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with byte-offset buffer views"]
    fn off_grid_typed_views_read_the_exact_bytes() {
        let mut gpu = Gpu::new();
        for (case, &offset) in OFFSETS.iter().enumerate() {
            let (source, data) = gpu.source();
            gpu.fill(data, case, &[offset]);
            assert!(
                gpu.view(0, &source, offset, 3, false),
                "byte-offset view at {offset} must be taken"
            );
            let got = read_once(&mut gpu, &source, 3, case, 0, D3D12_RESOURCE_STATE_COMMON);
            assert_eq!(got, expected(case, 3), "exact bytes from offset {offset}");
        }
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with byte-offset buffer views"]
    fn aligned_typed_views_keep_the_by_element_path() {
        let mut gpu = Gpu::new();
        let (source, data) = gpu.source();
        // 12 * 100: on an element, made by `FirstElement` as before.
        gpu.fill(data, 0, &[1_200]);
        assert!(gpu.view(1, &source, 1_200, 8, true));
        let got = read_once(&mut gpu, &source, 3, 0, 1, D3D12_RESOURCE_STATE_COMMON);
        assert_eq!(got, expected(0, 3), "the aligned view's exact bytes");
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with byte-offset buffer views"]
    fn a_view_whose_last_element_ends_at_the_copy_end_is_taken() {
        let mut gpu = Gpu::new();
        let (source, data) = gpu.source();
        let offset = SOURCE_BYTES - 36;
        gpu.fill(data, 0, &[offset]);
        assert_eq!(offset % 12, 8, "the view begins off an element");
        assert!(
            gpu.view(2, &source, offset, 3, false),
            "a byte-offset view ending at the copy's last byte must be taken"
        );
        let got = read_once(&mut gpu, &source, 3, 0, 2, D3D12_RESOURCE_STATE_COMMON);
        assert_eq!(got, expected(0, 3), "the copy's last three elements");
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with byte-offset buffer views"]
    fn a_refused_view_leaves_its_slot_and_the_device_alone() {
        let mut gpu = Gpu::new();
        let (source, data) = gpu.source();
        gpu.fill(data, 0, &[OFFSETS[0]]);
        let slot = 3;
        assert!(gpu.view(slot, &source, OFFSETS[0], 3, false));
        let output = gpu.output();
        let readback = gpu.readback();
        let commands = gpu.record(
            &source,
            slot,
            3,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            &output,
            &readback,
        );
        let value = gpu.execute(&commands);
        gpu.wait(value);
        assert_eq!(gpu.read(&readback), expected(0, 3));

        // R32G32B32_FLOAT needs a 4-byte-aligned offset; 2 is not one, so the
        // runtime refuses the view (and must not remove the device).
        assert!(
            !gpu.view(slot, &source, 2, 3, false),
            "an invalid byte-offset view must be refused"
        );
        // The slot still holds the view that worked.
        let output = gpu.output();
        let readback = gpu.readback();
        let commands = gpu.record(
            &source,
            slot,
            3,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            &output,
            &readback,
        );
        let value = gpu.execute(&commands);
        gpu.wait(value);
        assert_eq!(
            gpu.read(&readback),
            expected(0, 3),
            "the refused call left the slot as it was"
        );
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with byte-offset buffer views"]
    fn views_are_remade_for_updated_and_replaced_resources() {
        let mut gpu = Gpu::new();
        let (source, data) = gpu.source();
        gpu.fill(data, 0, &[OFFSETS[2]]);
        assert!(gpu.view(4, &source, OFFSETS[2], 3, false));
        assert_eq!(
            read_once(&mut gpu, &source, 3, 0, 4, D3D12_RESOURCE_STATE_COMMON),
            expected(0, 3)
        );

        // The title updates the same bytes: the same slot remade reads them.
        gpu.fill(data, 1, &[OFFSETS[2]]);
        assert!(gpu.view(4, &source, OFFSETS[2], 3, false));
        assert_eq!(
            read_once(
                &mut gpu,
                &source,
                3,
                1,
                4,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
            ),
            expected(1, 3)
        );

        // The resource is replaced: a new buffer and a remade slot read it.
        let (replacement, replacement_data) = gpu.source();
        gpu.fill(replacement_data, 2, &[OFFSETS[2]]);
        assert!(gpu.view(4, &replacement, OFFSETS[2], 3, false));
        assert_eq!(
            read_once(&mut gpu, &replacement, 3, 2, 4, D3D12_RESOURCE_STATE_COMMON),
            expected(2, 3)
        );
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with byte-offset buffer views"]
    fn a_view_made_while_another_is_in_flight_reads_its_own_source() {
        let mut gpu = Gpu::new();
        let (first, first_data) = gpu.source();
        let (second, second_data) = gpu.source();
        gpu.fill(first_data, 0, &[OFFSETS[0]]);
        gpu.fill(second_data, 1, &[OFFSETS[3]]);

        assert!(gpu.view(5, &first, OFFSETS[0], 3, false));
        let first_output = gpu.output();
        let first_readback = gpu.readback();
        let first_commands = gpu.record(
            &first,
            5,
            3,
            D3D12_RESOURCE_STATE_COMMON,
            &first_output,
            &first_readback,
        );
        let first_value = gpu.execute(&first_commands);

        // While the first dispatch is in flight, the second source and its
        // slot (another one) are made; both sources stay alive through the
        // wait, as a list's kept resources do.
        assert!(gpu.view(6, &second, OFFSETS[3], 3, false));
        let second_output = gpu.output();
        let second_readback = gpu.readback();
        let second_commands = gpu.record(
            &second,
            6,
            3,
            D3D12_RESOURCE_STATE_COMMON,
            &second_output,
            &second_readback,
        );
        let second_value = gpu.execute(&second_commands);
        assert!(first_value < second_value);
        gpu.wait(second_value);
        assert_eq!(
            gpu.read(&first_readback),
            expected(0, 3),
            "the earlier in-flight view"
        );
        assert_eq!(gpu.read(&second_readback), expected(1, 3), "the later view");
        drop((first, second));
    }
}
