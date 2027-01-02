// Empty-type equality comparisons (`[T; 0] == [T; 0]`, `unit == unit`) fold in SSA
// constant propagation so algebraic simplifications like `x && a == b -> x` fire
// before code generation, and `visit_return` emits distinct cloned output registers.

fn unit() {}

program test.aleo {
    fn main() {}

    view fn empty_array_and(x: bool, a: [u8; 0], b: [u8; 0]) -> (bool, bool) {
        return (x, x && a == b);
    }

    view fn empty_array_neq(x: bool, a: [u8; 0], b: [u8; 0]) -> (bool, bool) {
        return (x, x && a != b);
    }

    view fn unit_and(x: bool) -> (bool, bool) {
        let u = unit();
        let v = unit();
        return (x, x && u == v);
    }

    view fn empty_array_negated_and(x: bool, a: [u8; 0], b: [u8; 0]) -> (bool, bool) {
        return (x, !x && a == b);
    }

    @noupgrade
    constructor() {}
}
