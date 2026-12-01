pub const CMD_STATS: u8 = 169;
pub const PACKET_LEN: usize = 20;

pub fn pack_cmd(
    cmd: u8,
    x: u8,
    y: u8,
    ex: u8,
    ey: u8,
    payload: &mut [u8; PACKET_LEN],
) -> [u8; PACKET_LEN] {
    let (x, y, ex, ey) = (u16::from(x), u16::from(y), u16::from(ex), u16::from(ey));
    payload[0] = (x >> 2) as u8;
    payload[1] = (((x & 3) << 6) + (y >> 4)) as u8;
    payload[2] = (((y & 15) << 4) + (ex >> 6)) as u8;
    payload[3] = (((ex & 63) << 2) + (ey >> 8)) as u8;
    payload[4] = (ey & 0xff) as u8;
    payload[5] = cmd;
    *payload
}

pub fn two_digits(value: u8) -> (u8, u8) {
    ((value % 100) / 10, value % 10)
}

pub fn temp_byte(celsius: f32) -> u8 {
    celsius.trunc().clamp(0.0, 99.0) as u8
}

pub fn stats_packet(cpu_celsius: f32, gpu_celsius: f32, frame: u8) -> [u8; PACKET_LEN] {
    let cpu = temp_byte(cpu_celsius);
    let gpu = temp_byte(gpu_celsius);
    let mut payload = [0_u8; PACKET_LEN];
    let (cpu_tens, cpu_ones) = two_digits(cpu);
    let (gpu_tens, gpu_ones) = two_digits(gpu);
    payload[6] = cpu_tens;
    payload[7] = cpu_ones;
    payload[8] = gpu_tens;
    payload[9] = gpu_ones;
    payload[10] = frame;
    payload[11] = frame;
    pack_cmd(CMD_STATS, cpu, gpu, cpu, 0, &mut payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_matches_reverse_engineered_layout() {
        let packet = stats_packet(45.9, 67.2, 3);
        assert_eq!(packet.len(), 20);
        assert_eq!(packet[5], 169);
        assert_eq!(&packet[6..10], &[4, 5, 6, 7]);
        assert_eq!(packet[10], 3);
        assert_eq!(packet[11], 3);
        assert!(packet[12..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn header_packing_matches_python_driver() {
        let mut payload = [0_u8; PACKET_LEN];
        let packet = pack_cmd(169, 45, 67, 45, 0, &mut payload);
        assert_eq!(&packet[..6], &[11, 68, 48, 180, 0, 169]);
    }

    #[test]
    fn temperatures_are_truncated_and_clamped() {
        assert_eq!(temp_byte(45.9), 45);
        assert_eq!(temp_byte(-2.0), 0);
        assert_eq!(temp_byte(120.0), 99);
    }
}
