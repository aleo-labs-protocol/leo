// `unwrap_or` in the arguments of a dynamic mapping op or dynamic call.
export interface ZkStore {
    mapping mp1: u64 => u64;
    fn ping(x: u64) -> u64;
}

program main.aleo: ZkStore {
    mapping mp1: u64 => u64;

    fn ping(x: u64) -> u64 {
        return x;
    }

    fn call_dynamic(x: u64, some: bool) -> u64 {
        let o: u64? = some ? x : none;
        return ZkStore@('main')::ping(o.unwrap_or(1u64));
    }

    fn main(x: u64) -> Final {
        let fin: Final = final {
            let o: u64? = x;
            let v0: u64 = ZkStore@('main')::mp1.get_or_use(o.unwrap_or(0u64), 0u64);
            let present: bool = ZkStore@('main')::mp1.contains(o.unwrap_or(1u64));
            assert(present || v0 == 0u64);
        };
        return fin;
    }

    @noupgrade
    constructor() {}
}
