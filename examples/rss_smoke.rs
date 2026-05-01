fn main() {
    cronos::set_streaming(true);
    cronos::set_ram(true);

    cronos::clock("alloc-1gb");
    let v1: Vec<u8> = vec![7u8; 1 << 30];
    std::hint::black_box(&v1);
    cronos::clock("alloc-1gb");

    cronos::clock("alloc-2gb");
    let v2: Vec<u8> = vec![3u8; 2 << 30];
    std::hint::black_box(&v2);
    cronos::clock("alloc-2gb");

    drop(v1);
    drop(v2);

    cronos::clock("after-free");
    std::thread::sleep(std::time::Duration::from_millis(20));
    cronos::clock("after-free");

    cronos::print();
}
