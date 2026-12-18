program app.aleo;

function call_direct:
    input r0 as u32.private;
    add r0 2u32 into r1;
    output r1 as u32.private;

function call_nested:
    input r0 as u32.private;
    add r0 3u32 into r1;
    add r1 r1 into r2;
    output r2 as u32.private;

constructor:
    assert.eq edition 0u16;
