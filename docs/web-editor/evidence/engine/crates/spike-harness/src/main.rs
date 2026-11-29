use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [film, print, config, input, w, h, backend, out] = &a[..] else {
        panic!("film print config input.f32 w h cpu|wgpu out.f64");
    };
    let (w, h): (u32, u32) = (w.parse().unwrap(), h.parse().unwrap());
    let bytes = std::fs::read(input).unwrap();
    let data: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    println!("{}", spike_harness::probe_fs(film, print));
    let b: Box<dyn spektrafilm_gpu::ComputeBackend> = match backend.as_str() {
        "cpu" => Box::new(spektrafilm_gpu::cpu_backend::CpuBackend),
        #[cfg(feature = "wgpu")]
        "wgpu" => Box::new(spektrafilm_gpu::wgpu_backend::WgpuBackend::new().expect("no wgpu adapter/device")),
        _ => panic!("backend not built"),
    };
    let t = Instant::now();
    let p = spike_harness::build(film, print, config).unwrap();
    #[cfg(feature = "wgpu")]
    if backend == "wgpu" {
        println!("{}", spektrafilm_gpu::wgpu_backend::spike_adapter_report());
    }
    println!("backend={} build_ms={:.1}", b.name(), t.elapsed().as_secs_f64() * 1e3);
    let mut r = Vec::new();
    for i in 0..3 {
        let img = spike_harness::image(&data, w, h);
        let t = Instant::now();
        r = spike_harness::render(&p, img, b.as_ref());
        println!("render[{}] {:.1} ms", if i == 0 { "cold" } else { "warm" }, t.elapsed().as_secs_f64() * 1e3);
    }
    let o: Vec<u8> = r.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(out, o).unwrap();
}
