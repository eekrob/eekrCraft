use crate::models::{ComponentStage, ComponentStatus, DiskInfo, GraphicsAdapter, HardwareInfo};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrPerformance",
    stage: ComponentStage::Available,
};

pub fn inspect() -> HardwareInfo {
    let system = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    );
    let cpu = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim())
        .filter(|brand| !brand.is_empty())
        .map(str::to_owned);
    let mut disks: Vec<_> = Disks::new_with_refreshed_list()
        .list()
        .iter()
        .filter(|disk| disk.total_space() > 0)
        .map(|disk| {
            let mount_point = disk.mount_point().to_string_lossy().into_owned();
            let name = disk.name().to_string_lossy();
            DiskInfo {
                name: if name.trim().is_empty() {
                    mount_point.clone()
                } else {
                    name.into_owned()
                },
                mount_point,
                total_bytes: disk.total_space(),
                available_bytes: disk.available_space(),
            }
        })
        .collect();
    disks.sort_unstable_by(|left, right| left.mount_point.cmp(&right.mount_point));
    let (gpus, gpu_error) = match graphics_adapters() {
        Ok(devices) => (devices, None),
        Err(error) => (Vec::new(), Some(error)),
    };
    let memory_bytes = system.total_memory();
    let memory_gib = memory_bytes / (1024 * 1024 * 1024);
    HardwareInfo {
        cpu,
        logical_cores: system.cpus().len(),
        physical_cores: System::physical_core_count(),
        memory_bytes,
        available_memory_bytes: system.available_memory(),
        recommended_memory_gib: (memory_gib / 2).clamp(1, 12),
        maximum_memory_gib: if memory_gib > 0 {
            memory_gib.saturating_sub(2).clamp(1, 64)
        } else {
            12
        },
        gpus,
        disks,
        gpu_error,
    }
}

#[cfg(windows)]
fn graphics_adapters() -> Result<Vec<GraphicsAdapter>, String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND, IDXGIFactory1,
    };

    // DXGI owns the returned COM interfaces. Each call uses a valid factory or adapter.
    unsafe {
        let factory: IDXGIFactory1 =
            CreateDXGIFactory1().map_err(|error| format!("DXGI: {error}"))?;
        let mut devices = Vec::new();
        for index in 0..64 {
            let adapter = match factory.EnumAdapters1(index) {
                Ok(adapter) => adapter,
                Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(error) => return Err(format!("Не удалось получить видеокарты: {error}")),
            };
            let desc = adapter
                .GetDesc1()
                .map_err(|error| format!("Не удалось прочитать данные видеокарты: {error}"))?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = desc
                .Description
                .iter()
                .position(|value| *value == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..end]);
            if !name.trim().is_empty() {
                devices.push(GraphicsAdapter {
                    name,
                    dedicated_memory_bytes: desc.DedicatedVideoMemory as u64,
                });
            }
        }
        Ok(devices)
    }
}

#[cfg(not(windows))]
fn graphics_adapters() -> Result<Vec<GraphicsAdapter>, String> {
    Err("Для этой платформы определение графических адаптеров пока недоступно.".into())
}
