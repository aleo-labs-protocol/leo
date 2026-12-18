fn twice(v: u32) -> u32 {
    return v + v;
}

// Calls a generic function of `dep_lib`, which only this library depends on.
export fn direct::[N: u32](x: u32) -> u32 {
    return dep_lib::g::[N](x);
}

// The same call, as the argument of another call.
export fn nested::[N: u32](x: u32) -> u32 {
    return twice(dep_lib::g::[N](x));
}
