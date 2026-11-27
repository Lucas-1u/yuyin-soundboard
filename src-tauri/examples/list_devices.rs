use cpal::traits::{DeviceTrait, HostTrait};

fn main() {
    let host = cpal::default_host();
    println!("=== 默认输入 ===");
    println!("  {:?}", host.default_input_device().and_then(|d| d.name().ok()));
    println!("=== 默认输出 ===");
    println!("  {:?}", host.default_output_device().and_then(|d| d.name().ok()));

    println!("=== 所有输入设备 ===");
    if let Ok(ds) = host.input_devices() {
        for d in ds {
            println!("  IN : {:?}", d.name().ok());
        }
    }
    println!("=== 所有输出设备 ===");
    if let Ok(ds) = host.output_devices() {
        for d in ds {
            println!("  OUT: {:?}", d.name().ok());
        }
    }
}
