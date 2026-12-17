//! Only the selected document's bytes can cross into PDFium. No WASI,
//! JavaScript, filesystem, network, process environment or system fonts.
use super::source::Source;
use std::sync::LazyLock;
use wasmtime::{
    Caller, Config, Engine, ExternType, Func, Instance, Linker, Memory, Module, Ref, Result, Store,
    StoreLimits, StoreLimitsBuilder, Val, bail, ensure,
};

pub(super) struct Host {
    pub source: Source,
    limits: StoreLimits,
    depth: u8,
}

static MODULE: LazyLock<Result<Module>> = LazyLock::new(|| {
    let mut config = Config::new();
    config.consume_fuel(true);
    let engine = Engine::new(&config)?;
    // SAFETY: this is exclusively build.rs output, compiled from a locked
    // dependency with this version of Wasmtime and embedded at link time.
    unsafe {
        Module::deserialize(
            &engine,
            include_bytes!(concat!(env!("OUT_DIR"), "/pdfium.cwasm")),
        )
    }
});

fn memory(caller: &mut Caller<Host>) -> Result<Memory> {
    caller
        .get_export("memory")
        .and_then(|e| e.into_memory())
        .ok_or_else(|| wasmtime::format_err!("Missing PDF memory"))
}

fn grow(mut caller: Caller<Host>, requested: u32) -> Result<i32> {
    let mem = memory(&mut caller)?;
    let pages = u64::from(requested).div_ceil(65536);
    let extra = pages.saturating_sub(mem.size(&caller));
    mem.grow(&mut caller, extra)?;
    Ok(1)
}

// The Emscripten module uses these trampolines around some codec calls.
// Only forward into the same instance, and stop on exceptions or recursion.
async fn invoke(mut caller: Caller<'_, Host>, args: &[Val], results: &mut [Val]) -> Result<()> {
    ensure!(caller.data().depth < 8, "Nested PDF calls");
    let table = caller
        .get_export("__indirect_function_table")
        .unwrap()
        .into_table()
        .unwrap();
    let index = u64::from(args[0].unwrap_i32() as u32);
    let Some(Ref::Func(Some(func))) = table.get(&mut caller, index) else {
        bail!("Invalid PDF function");
    };
    caller.data_mut().depth += 1;
    func.call_async(&mut caller, &args[1..], results).await?;
    caller.data_mut().depth -= 1;
    Ok(())
}

pub(super) async fn instantiate(source: Source) -> Result<(Store<Host>, Instance, u32)> {
    let module = MODULE.as_ref().map_err(|e| wasmtime::format_err!("{e}"))?;
    let mut linker = Linker::<Host>::new(module.engine());
    linker.func_wrap("env", "emscripten_resize_heap", grow)?;
    for import in module.imports() {
        let ExternType::Func(ty) = import.ty() else {
            bail!("Unknown PDF import")
        };
        let name = import.name();
        if name.starts_with("invoke_") {
            linker.func_new_async("env", name, ty, |caller, args, results| {
                Box::new(invoke(caller, args, results))
            })?;
        } else if name.starts_with("__syscall_") || name.starts_with("fd_") {
            let denied = if name.starts_with("fd_") { 8 } else { -52 };
            linker.func_new(import.module(), name, ty, move |_, _, results| {
                results[0] = Val::I32(denied);
                Ok(())
            })?;
        }
    }
    linker.func_wrap(
        "wasi_snapshot_preview1",
        "environ_sizes_get",
        |mut caller: Caller<Host>, n: u32, len: u32| -> Result<i32> {
            let mem = memory(&mut caller)?;
            mem.write(&mut caller, n as usize, &[0; 4])?;
            mem.write(&mut caller, len as usize, &[0; 4])?;
            Ok(0)
        },
    )?;
    linker.func_wrap("wasi_snapshot_preview1", "environ_get", |_: u32, _: u32| 0)?;
    linker.func_wrap("env", "emscripten_date_now", || 0.0_f64)?;
    linker.define_unknown_imports_as_traps(module)?;

    let limits = StoreLimitsBuilder::new()
        .memory_size(256 * 1024 * 1024)
        .table_elements(4096)
        .trap_on_grow_failure(true)
        .build();
    let mut store = Store::new(
        module.engine(),
        Host {
            source,
            limits,
            depth: 0,
        },
    );
    store.limiter(|host| &mut host.limits);
    // Yield even in a tight loop so task cancellation and timeouts work.
    store.set_fuel(super::FUEL)?;
    store.fuel_async_yield_interval(Some(2_000_000))?;
    let instance = linker.instantiate_async(&mut store, module).await?;
    let read = Func::wrap_async(
        &mut store,
        |mut caller: Caller<Host>, (_, offset, ptr, len): (u32, u32, u32, u32)| {
            Box::new(async move {
                let (mem, host) = memory(&mut caller)?.data_and_store_mut(&mut caller);
                let dest = mem
                    .get_mut(ptr as usize..)
                    .and_then(|s| s.get_mut(..len as usize))
                    .ok_or_else(|| wasmtime::format_err!("Invalid PDF buffer"))?;
                host.source
                    .read(u64::from(offset), dest)
                    .await
                    .map_err(wasmtime::Error::from_anyhow)?;
                Ok(1_i32)
            })
        },
    );
    let table = instance
        .get_table(&mut store, "__indirect_function_table")
        .unwrap();
    let callback = table.grow(&mut store, 1, Ref::Func(Some(read)))?;
    Ok((store, instance, callback as u32))
}
