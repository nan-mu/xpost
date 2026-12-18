//! Native EXB2 map baselines. Each round owns eight counters.
use crate::Workload;
use core::hint::black_box;

pub struct Map;

impl Workload for Map {
    #[cfg(feature = "map_array")]
    const TASK_ID: u8 = 8;
    #[cfg(feature = "map_hash")]
    const TASK_ID: u8 = 9;
    const MIN_N: usize = 1;
    const MAX_N: usize = 128;
    const MAX_VARIANT: u32 = 1;

    fn layout(_: usize, _: u32) -> (usize, usize) {
        (0, 0)
    }

    fn round(n: usize, variant: u32, _: &[u8], _: &mut [u8]) -> (u32, u32) {
        #[cfg(feature = "map_array")]
        let mut counters = [1u32, 2, 3, 4, 5, 6, 7, 8];
        #[cfg(feature = "map_hash")]
        let mut counters = {
            let mut table = heapless::index_map::FnvIndexMap::<u32, u32, 8>::new();
            for key in 0..8 {
                table.insert(key, key + 1).unwrap();
            }
            table
        };
        let mut sum = 0;
        if variant == 0 {
            for i in 0..n {
                let key = black_box(i) & 7;
                #[cfg(feature = "map_array")]
                let value = counters[key];
                #[cfg(feature = "map_hash")]
                let value = *counters.get(&(key as u32)).unwrap();
                sum += value;
            }
        } else {
            for i in 0..n {
                let key = black_box(i) & 7;
                let value = i as u32 + 11;
                #[cfg(feature = "map_array")]
                {
                    counters[key] = value;
                }
                #[cfg(feature = "map_hash")]
                {
                    counters.insert(key as u32, value).unwrap();
                }
                sum += value;
            }
        }
        let counters = black_box(&counters);
        let mut weighted = 0;
        for key in 0..8u32 {
            #[cfg(feature = "map_array")]
            let value = counters[key as usize];
            #[cfg(feature = "map_hash")]
            let value = *counters.get(&key).unwrap();
            weighted += (key + 1) * value;
        }
        (sum, weighted)
    }
}
