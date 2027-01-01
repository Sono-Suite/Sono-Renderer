//! Compiles the Watch-to-WebAssembly compiler's output to native code with
//! Cranelift. The compiled callbacks share this process's memory, so they run
//! through the same bridge as in the browser (`jit_bridge.rs`).
//!
//! Only the instructions that compiler emits are translated; anything else is a
//! compile error, and the interpreter runs instead.

use super::jit_bridge::{self, Ctx};
use crate::watch_wasm_jit::CompiledWasmModule;
use anyhow::{anyhow, bail, Context as _, Result};
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    types, AbiParam, Block, BlockArg, FuncRef, InstBuilder, MemFlagsData, SigRef, Signature, Type,
    Value,
};
use cranelift_codegen::isa::CallConv;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{ArenaMemoryProvider, JITBuilder, JITModule};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module as _, ModuleReloc};
use wasmparser::{BlockType, FunctionBody, Operator, Parser, Payload, ValType};

/// Byte offsets the compiler uses within its context.
const WASM_SLABS: u64 = 8;

pub(crate) struct NativeProgram {
    /// Owns the code `entries` points into.
    module: Option<JITModule>,
    /// Function address by entry node; 0 means not compiled.
    entries: Vec<usize>,
    code_bytes: u64,
}

// SAFETY: after `finalize_definitions` the module is only ever dropped, and the
// code it owns is immutable.
unsafe impl Send for NativeProgram {}
// SAFETY: as above.
unsafe impl Sync for NativeProgram {}

impl Drop for NativeProgram {
    fn drop(&mut self) {
        if let Some(module) = self.module.take() {
            // SAFETY: no callback can be running, as each holds an `Arc` of this.
            unsafe { module.free_memory() };
        }
    }
}

#[derive(Clone)]
struct FuncType {
    params: Vec<Type>,
    results: Vec<Type>,
}

#[derive(Default)]
struct Parsed<'a> {
    types: Vec<FuncType>,
    imports: Vec<(String, u32)>,
    functions: Vec<u32>,
    elements: Vec<u32>,
    exports: Vec<(String, u32)>,
    bodies: Vec<FunctionBody<'a>>,
}

fn native_type(ty: ValType) -> Result<Type> {
    match ty {
        ValType::I32 => Ok(types::I32),
        ValType::F32 => Ok(types::F32),
        ValType::F64 => Ok(types::F64),
        other => bail!("unsupported value type {other:?}"),
    }
}

fn parse(bytes: &[u8]) -> Result<Parsed<'_>> {
    let mut parsed = Parsed::default();
    for payload in Parser::new(0).parse_all(bytes) {
        match payload? {
            Payload::TypeSection(reader) => {
                for ty in reader.into_iter_err_on_gc_types() {
                    let ty = ty?;
                    parsed.types.push(FuncType {
                        params: ty
                            .params()
                            .iter()
                            .map(|&t| native_type(t))
                            .collect::<Result<_>>()?,
                        results: ty
                            .results()
                            .iter()
                            .map(|&t| native_type(t))
                            .collect::<Result<_>>()?,
                    });
                }
            }
            Payload::ImportSection(reader) => {
                for import in reader.into_imports() {
                    let import = import?;
                    if let wasmparser::TypeRef::Func(ty) = import.ty {
                        parsed.imports.push((import.name.to_owned(), ty));
                    }
                }
            }
            Payload::FunctionSection(reader) => {
                for ty in reader {
                    parsed.functions.push(ty?);
                }
            }
            Payload::ExportSection(reader) => {
                for export in reader {
                    let export = export?;
                    if export.kind == wasmparser::ExternalKind::Func {
                        parsed.exports.push((export.name.to_owned(), export.index));
                    }
                }
            }
            Payload::ElementSection(reader) => {
                for element in reader {
                    if let wasmparser::ElementItems::Functions(items) = element?.items {
                        for item in items {
                            parsed.elements.push(item?);
                        }
                    }
                }
            }
            Payload::CodeSectionEntry(body) => parsed.bodies.push(body),
            _ => {}
        }
    }
    Ok(parsed)
}

/// Helpers are only called by compiled code, so on x86-64 they use the
/// convention with no callee-saved vector registers, which is much cheaper
/// than the Windows one.
#[cfg(target_arch = "x86_64")]
const HELPER_CALL: Option<CallConv> = Some(CallConv::SystemV);
#[cfg(not(target_arch = "x86_64"))]
const HELPER_CALL: Option<CallConv> = None;

/// Stands in for a table index outside the module's table.
#[cfg(target_arch = "x86_64")]
extern "sysv64" fn bad_index(ctx: *mut Ctx) -> f32 {
    fail_callback(ctx)
}
#[cfg(not(target_arch = "x86_64"))]
extern "C" fn bad_index(ctx: *mut Ctx) -> f32 {
    fail_callback(ctx)
}

/// Deepest chain of compiled calls allowed. Native code has no guard against
/// running out of stack, so a deeper or cyclic graph stays interpreted.
const MAX_CALL_DEPTH: u32 = 512;

/// Refuse a module whose calls can recurse or nest too deeply.
fn check_call_depth(parsed: &Parsed<'_>) -> Result<()> {
    let imports = parsed.imports.len();
    let mut calls = Vec::with_capacity(parsed.bodies.len());
    for body in &parsed.bodies {
        let mut callees = Vec::new();
        let mut table = false;
        for operator in body.get_operators_reader()? {
            match operator? {
                Operator::Call { function_index } => {
                    if let Some(index) = (function_index as usize).checked_sub(imports) {
                        callees.push(index);
                    }
                }
                Operator::CallIndirect { .. } => table = true,
                _ => {}
            }
        }
        calls.push((callees, table));
    }
    // One node stands for the table: it may reach any of its entries.
    let table = calls.len();
    calls.push((
        parsed
            .elements
            .iter()
            .filter_map(|&index| (index as usize).checked_sub(imports))
            .collect(),
        false,
    ));
    let edge = |from: usize, at: usize| -> Option<usize> {
        let (callees, uses_table) = &calls[from];
        callees
            .get(at)
            .copied()
            .or_else(|| (*uses_table && at == callees.len()).then_some(table))
    };
    // Depth-first, without using this thread's stack. 0 means unvisited and
    // `u32::MAX` means open.
    let mut depth = vec![0_u32; calls.len()];
    let mut height = vec![1_u32; calls.len()];
    for root in 0..calls.len() {
        if depth[root] != 0 {
            continue;
        }
        depth[root] = u32::MAX;
        let mut open = vec![(root, 0)];
        while let Some(&mut (node, ref mut at)) = open.last_mut() {
            let next = edge(node, *at);
            *at += 1;
            match next {
                Some(child) if depth[child] == 0 => {
                    depth[child] = u32::MAX;
                    open.push((child, 0));
                }
                Some(child) if depth[child] == u32::MAX => bail!("compiled calls recurse"),
                Some(child) => height[node] = height[node].max(depth[child] + 1),
                None => {
                    depth[node] = height[node];
                    if depth[node] > MAX_CALL_DEPTH {
                        bail!("compiled calls nest too deeply");
                    }
                    open.pop();
                    if let Some(&(parent, _)) = open.last() {
                        height[parent] = height[parent].max(depth[node] + 1);
                    }
                }
            }
        }
    }
    Ok(())
}

fn fail_callback(ctx: *mut Ctx) -> f32 {
    // SAFETY: compiled code passes the context it was called with.
    unsafe { (*ctx).globals[jit_bridge::GLOBAL_STATUS] = 1 };
    0.0
}

struct Globals {
    module: JITModule,
    pointer: Type,
    /// Every function in module index order: imports, then definitions.
    ids: Vec<FuncId>,
    signatures: Vec<FuncType>,
    table: DataId,
    table_len: usize,
    definition_count: u32,
}

enum Frame {
    Block,
    Loop { header: Block },
    If { other: Block, has_else: bool },
}

struct Control {
    frame: Frame,
    end: Block,
    result: Option<Type>,
    height: usize,
}

struct Translator<'a, 'b> {
    builder: FunctionBuilder<'b>,
    globals: &'a mut Globals,
    types: &'a [FuncType],
    ctx: Value,
    stack: Vec<Value>,
    control: Vec<Control>,
    locals: Vec<Variable>,
    callees: std::collections::HashMap<u32, FuncRef>,
    indirect: Option<SigRef>,
    /// Set after a branch, until the enclosing frame's `else` or `end`.
    dead: Option<usize>,
}

impl Translator<'_, '_> {
    fn pop(&mut self) -> Result<Value> {
        self.stack.pop().context("value stack underflow")
    }

    fn is_pointer(&self, value: Value) -> bool {
        self.builder.func.dfg.value_type(value) == self.globals.pointer
    }

    fn block_result(ty: BlockType) -> Result<Option<Type>> {
        match ty {
            BlockType::Empty => Ok(None),
            BlockType::Type(ty) => native_type(ty).map(Some),
            BlockType::FuncType(_) => bail!("unsupported block type"),
        }
    }

    fn end_block(&mut self, result: Option<Type>) -> Block {
        let block = self.builder.create_block();
        if let Some(ty) = result {
            self.builder.append_block_param(block, ty);
        }
        block
    }

    fn branch_args(&self, depth: u32) -> Result<(Block, Vec<BlockArg>)> {
        let index = self
            .control
            .len()
            .checked_sub(1 + depth as usize)
            .context("branch depth out of range")?;
        let control = &self.control[index];
        if let Frame::Loop { header } = control.frame {
            return Ok((header, Vec::new()));
        }
        let args = match control.result {
            Some(_) => vec![BlockArg::Value(
                *self.stack.last().context("branch without a value")?,
            )],
            None => Vec::new(),
        };
        Ok((control.end, args))
    }

    fn jump_to_end(&mut self) -> Result<()> {
        let control = self.control.last().context("no open frame")?;
        let (end, result) = (control.end, control.result);
        let args = match result {
            Some(_) => vec![BlockArg::Value(self.pop()?)],
            None => Vec::new(),
        };
        self.builder.ins().jump(end, &args);
        Ok(())
    }

    fn call_function(&mut self, index: u32) -> Result<()> {
        let id = *self
            .globals
            .ids
            .get(index as usize)
            .context("unknown function")?;
        let signature = self.globals.signatures[index as usize].clone();
        let module = &mut self.globals.module;
        let builder = &mut self.builder;
        let callee = *self
            .callees
            .entry(index)
            .or_insert_with(|| module.declare_func_in_func(id, builder.func));
        let imported = self.stack.len().checked_sub(signature.params.len());
        let mut args = self
            .stack
            .split_off(imported.context("call without its arguments")?);
        if index >= self.globals.import_count() {
            args.insert(0, self.ctx);
        }
        let call = self.builder.ins().call(callee, &args);
        self.stack
            .extend_from_slice(self.builder.inst_results(call));
        Ok(())
    }

    fn call_table(&mut self, type_index: u32) -> Result<()> {
        let ty = self.types[type_index as usize].clone();
        if !ty.params.is_empty() {
            bail!("unsupported indirect call");
        }
        let index = self.pop()?;
        let pointer = self.globals.pointer;
        let signature = match self.indirect {
            Some(signature) => signature,
            None => {
                let mut signature = self.globals.module.make_signature();
                signature.params.push(AbiParam::new(pointer));
                if let Some(convention) = HELPER_CALL {
                    signature.call_conv = convention;
                }
                signature
                    .returns
                    .extend(ty.results.iter().map(|&t| AbiParam::new(t)));
                let signature = self.builder.import_signature(signature);
                self.indirect = Some(signature);
                signature
            }
        };
        let length = self.globals.table_len as i64;
        let inside = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, index, length);
        let limit = self.builder.ins().iconst(types::I32, length);
        let index = self.builder.ins().select(inside, index, limit);
        let offset = self.builder.ins().uextend(pointer, index);
        let offset = self.builder.ins().imul_imm_s(offset, 8);
        let data = self
            .globals
            .module
            .declare_data_in_func(self.globals.table, self.builder.func);
        let table = self.builder.ins().symbol_value(pointer, data);
        let slot = self.builder.ins().iadd(table, offset);
        let callee = self
            .builder
            .ins()
            .load(pointer, MemFlagsData::trusted(), slot, 0);
        let call = self
            .builder
            .ins()
            .call_indirect(signature, callee, &[self.ctx]);
        self.stack
            .extend_from_slice(self.builder.inst_results(call));
        Ok(())
    }

    fn compare(&mut self, condition: FloatCC) -> Result<()> {
        let b = self.pop()?;
        let a = self.pop()?;
        let flag = self.builder.ins().fcmp(condition, a, b);
        let value = self.builder.ins().uextend(types::I32, flag);
        self.stack.push(value);
        Ok(())
    }

    fn int_compare(&mut self, condition: IntCC) -> Result<()> {
        let b = self.pop()?;
        let a = self.pop()?;
        let flag = self.builder.ins().icmp(condition, a, b);
        let value = self.builder.ins().uextend(types::I32, flag);
        self.stack.push(value);
        Ok(())
    }

    fn unary(&mut self, f: impl FnOnce(&mut FunctionBuilder<'_>, Value) -> Value) -> Result<()> {
        let a = self.pop()?;
        let value = f(&mut self.builder, a);
        self.stack.push(value);
        Ok(())
    }

    fn binary(
        &mut self,
        f: impl FnOnce(&mut FunctionBuilder<'_>, Value, Value) -> Value,
    ) -> Result<()> {
        let b = self.pop()?;
        let a = self.pop()?;
        let value = f(&mut self.builder, a, b);
        self.stack.push(value);
        Ok(())
    }

    /// Where a wasm address and static offset point natively.
    fn address(&mut self, offset: u64) -> Result<(Value, i32)> {
        let base = self.pop()?;
        if !self.is_pointer(base) {
            bail!("memory access through a value that is not a pointer");
        }
        Ok((base, i32::try_from(offset)?))
    }

    fn operator(&mut self, operator: Operator<'_>) -> Result<()> {
        if let Some(nested) = self.dead {
            match operator {
                Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } => {
                    self.dead = Some(nested + 1);
                    return Ok(());
                }
                Operator::End if nested > 0 => {
                    self.dead = Some(nested - 1);
                    return Ok(());
                }
                Operator::Else if nested == 0 => {}
                Operator::End => {}
                _ => return Ok(()),
            }
        }
        let flags = MemFlagsData::trusted();
        match operator {
            Operator::Block { blockty } => {
                let result = Self::block_result(blockty)?;
                let end = self.end_block(result);
                self.control.push(Control {
                    frame: Frame::Block,
                    end,
                    result,
                    height: self.stack.len(),
                });
            }
            Operator::Loop { blockty } => {
                let result = Self::block_result(blockty)?;
                let end = self.end_block(result);
                let header = self.builder.create_block();
                self.builder.ins().jump(header, &[]);
                self.builder.switch_to_block(header);
                self.control.push(Control {
                    frame: Frame::Loop { header },
                    end,
                    result,
                    height: self.stack.len(),
                });
            }
            Operator::If { blockty } => {
                let condition = self.pop()?;
                let result = Self::block_result(blockty)?;
                let end = self.end_block(result);
                let then = self.builder.create_block();
                let other = self.builder.create_block();
                self.builder.ins().brif(condition, then, &[], other, &[]);
                self.builder.switch_to_block(then);
                self.control.push(Control {
                    frame: Frame::If {
                        other,
                        has_else: false,
                    },
                    end,
                    result,
                    height: self.stack.len(),
                });
            }
            Operator::Else => {
                if self.dead.take().is_none() {
                    self.jump_to_end()?;
                }
                let control = self.control.last_mut().context("else without if")?;
                let Frame::If {
                    other,
                    ref mut has_else,
                } = control.frame
                else {
                    bail!("else without if");
                };
                *has_else = true;
                let height = control.height;
                self.stack.truncate(height);
                self.builder.switch_to_block(other);
            }
            Operator::End => {
                let live = self.dead.take().is_none();
                let Some(control) = self.control.last() else {
                    return Ok(());
                };
                let (end, result, height) = (control.end, control.result, control.height);
                let missing_else = match control.frame {
                    Frame::If {
                        other,
                        has_else: false,
                    } => Some(other),
                    _ => None,
                };
                if live {
                    self.jump_to_end()?;
                }
                if let Some(other) = missing_else {
                    self.builder.switch_to_block(other);
                    self.builder.ins().jump(end, &[]);
                }
                self.control.pop();
                self.stack.truncate(height);
                self.builder.switch_to_block(end);
                if result.is_some() {
                    self.stack.push(self.builder.block_params(end)[0]);
                }
            }
            Operator::Br { relative_depth } => {
                let (block, args) = self.branch_args(relative_depth)?;
                self.builder.ins().jump(block, &args);
                self.dead = Some(0);
            }
            Operator::BrIf { relative_depth } => {
                let condition = self.pop()?;
                let (block, args) = self.branch_args(relative_depth)?;
                let next = self.builder.create_block();
                self.builder.ins().brif(condition, block, &args, next, &[]);
                self.builder.switch_to_block(next);
            }
            Operator::BrTable { targets } => {
                let index = self.pop()?;
                let mut depths = targets.targets().collect::<Result<Vec<_>, _>>()?;
                depths.push(targets.default());
                // One block per target, so each can pass that frame's value.
                let pads: Vec<Block> = depths.iter().map(|_| self.builder.create_block()).collect();
                let default = self.builder.func.dfg.block_call(pads[pads.len() - 1], &[]);
                let calls: Vec<_> = pads[..pads.len() - 1]
                    .iter()
                    .map(|&pad| self.builder.func.dfg.block_call(pad, &[]))
                    .collect();
                let table = self
                    .builder
                    .create_jump_table(cranelift_codegen::ir::JumpTableData::new(default, &calls));
                self.builder.ins().br_table(index, table);
                for (pad, depth) in pads.into_iter().zip(depths) {
                    self.builder.switch_to_block(pad);
                    let (block, args) = self.branch_args(depth)?;
                    self.builder.ins().jump(block, &args);
                }
                self.dead = Some(0);
            }
            Operator::Return => {
                let value = self.pop()?;
                self.builder.ins().return_(&[value]);
                self.dead = Some(0);
            }
            Operator::Call { function_index } => self.call_function(function_index)?,
            Operator::CallIndirect { type_index, .. } => self.call_table(type_index)?,
            Operator::Drop => {
                self.pop()?;
            }
            Operator::LocalGet { local_index } => {
                let value = self.builder.use_var(self.locals[local_index as usize]);
                self.stack.push(value);
            }
            Operator::LocalSet { local_index } => {
                let value = self.pop()?;
                self.builder
                    .def_var(self.locals[local_index as usize], value);
            }
            Operator::LocalTee { local_index } => {
                let value = *self.stack.last().context("empty stack")?;
                self.builder
                    .def_var(self.locals[local_index as usize], value);
            }
            Operator::GlobalGet { global_index } => {
                let index = global_index as usize;
                let pointer = self.globals.pointer;
                let value = match index {
                    jit_bridge::GLOBAL_CONTEXT => self.builder.ins().iadd_imm_s(self.ctx, 0),
                    jit_bridge::GLOBAL_DRAW => self
                        .builder
                        .ins()
                        .iadd_imm_s(self.ctx, core::mem::offset_of!(Ctx, draw) as i64),
                    _ => self.builder.ins().load(
                        types::I32,
                        flags,
                        self.ctx,
                        jit_bridge::global_offset(index),
                    ),
                };
                debug_assert!(
                    !matches!(index, jit_bridge::GLOBAL_CONTEXT | jit_bridge::GLOBAL_DRAW)
                        || self.builder.func.dfg.value_type(value) == pointer
                );
                self.stack.push(value);
            }
            Operator::GlobalSet { global_index } => {
                let value = self.pop()?;
                self.builder.ins().store(
                    flags,
                    value,
                    self.ctx,
                    jit_bridge::global_offset(global_index as usize),
                );
            }
            Operator::I32Load { memarg } => {
                // Only the slab descriptors are read as integers: a pointer,
                // then a length, for each.
                let (base, _) = self.address(0)?;
                let field = memarg
                    .offset
                    .checked_sub(WASM_SLABS)
                    .context("integer load outside the slab descriptors")?
                    / 4;
                let offset = core::mem::offset_of!(Ctx, slabs)
                    + field as usize * core::mem::size_of::<usize>();
                let ty = if field % 2 == 0 {
                    self.globals.pointer
                } else {
                    types::I32
                };
                let value = self
                    .builder
                    .ins()
                    .load(ty, flags, base, i32::try_from(offset)?);
                self.stack.push(value);
            }
            Operator::F64Load { memarg } => {
                let (base, offset) = self.address(memarg.offset)?;
                let value = self.builder.ins().load(types::F64, flags, base, offset);
                self.stack.push(value);
            }
            Operator::F32Store { memarg } | Operator::F64Store { memarg } => {
                let value = self.pop()?;
                let (base, offset) = self.address(memarg.offset)?;
                self.builder.ins().store(flags, value, base, offset);
            }
            Operator::I32Const { value } => {
                let value = self.builder.ins().iconst(types::I32, i64::from(value));
                self.stack.push(value);
            }
            Operator::F32Const { value } => {
                let value = self.builder.ins().f32const(f32::from_bits(value.bits()));
                self.stack.push(value);
            }
            Operator::I32Eqz => self.unary(|b, a| {
                let flag = b.ins().icmp_imm_s(IntCC::Equal, a, 0);
                b.ins().uextend(types::I32, flag)
            })?,
            Operator::I32LtU => self.int_compare(IntCC::UnsignedLessThan)?,
            Operator::I32GtU => self.int_compare(IntCC::UnsignedGreaterThan)?,
            Operator::I32Add => {
                let b = self.pop()?;
                let a = self.pop()?;
                let pointer = self.globals.pointer;
                let (a, b) = match (self.is_pointer(a), self.is_pointer(b)) {
                    (true, false) => (a, self.builder.ins().uextend(pointer, b)),
                    (false, true) => (self.builder.ins().uextend(pointer, a), b),
                    _ => (a, b),
                };
                let value = self.builder.ins().iadd(a, b);
                self.stack.push(value);
            }
            Operator::I32And => self.binary(|b, x, y| b.ins().band(x, y))?,
            Operator::I32Or => self.binary(|b, x, y| b.ins().bor(x, y))?,
            Operator::I32Shl => self.binary(|b, x, y| b.ins().ishl(x, y))?,
            Operator::F32Eq => self.compare(FloatCC::Equal)?,
            Operator::F32Ne => self.compare(FloatCC::NotEqual)?,
            Operator::F32Lt => self.compare(FloatCC::LessThan)?,
            Operator::F32Gt => self.compare(FloatCC::GreaterThan)?,
            Operator::F32Le => self.compare(FloatCC::LessThanOrEqual)?,
            Operator::F32Ge => self.compare(FloatCC::GreaterThanOrEqual)?,
            Operator::F32Abs => self.unary(|b, a| b.ins().fabs(a))?,
            Operator::F32Neg => self.unary(|b, a| b.ins().fneg(a))?,
            Operator::F32Ceil => self.unary(|b, a| b.ins().ceil(a))?,
            Operator::F32Floor => self.unary(|b, a| b.ins().floor(a))?,
            Operator::F32Trunc => self.unary(|b, a| b.ins().trunc(a))?,
            Operator::F32Nearest => self.unary(|b, a| b.ins().nearest(a))?,
            Operator::F32Sqrt => self.unary(|b, a| b.ins().sqrt(a))?,
            Operator::F32Add => self.binary(|b, x, y| b.ins().fadd(x, y))?,
            Operator::F32Sub => self.binary(|b, x, y| b.ins().fsub(x, y))?,
            Operator::F32Mul => self.binary(|b, x, y| b.ins().fmul(x, y))?,
            Operator::F32Div => self.binary(|b, x, y| b.ins().fdiv(x, y))?,
            Operator::F32Min => self.binary(|b, x, y| b.ins().fmin(x, y))?,
            Operator::F32Max => self.binary(|b, x, y| b.ins().fmax(x, y))?,
            Operator::F32Copysign => self.binary(|b, x, y| b.ins().fcopysign(x, y))?,
            Operator::I32TruncF32S => {
                self.unary(|b, a| b.ins().fcvt_to_sint_sat(types::I32, a))?;
            }
            Operator::F32ConvertI32S => {
                self.unary(|b, a| b.ins().fcvt_from_sint(types::F32, a))?;
            }
            Operator::F32DemoteF64 => self.unary(|b, a| b.ins().fdemote(types::F32, a))?,
            Operator::F64PromoteF32 => self.unary(|b, a| b.ins().fpromote(types::F64, a))?,
            other => bail!("unsupported instruction {other:?}"),
        }
        Ok(())
    }
}

impl Globals {
    fn import_count(&self) -> u32 {
        self.signatures.len() as u32 - self.definition_count
    }
}

fn host_symbols() -> [(&'static str, *const u8); 12] {
    macro_rules! symbol {
        ($name:literal, $function:ident) => {
            ($name, jit_bridge::$function as *const u8)
        };
    }
    [
        symbol!("host_pow", sono_jit_pow),
        symbol!("host_sin", sono_jit_sin),
        symbol!("host_cos", sono_jit_cos),
        symbol!("host_tan", sono_jit_tan),
        symbol!("host_log", sono_jit_log),
        symbol!("host_rem", sono_jit_rem),
        symbol!("host_mem_get", sono_jit_mem_get),
        symbol!("host_mem_set", sono_jit_mem_set),
        symbol!("host_mem_get_shifted", sono_jit_mem_get_shifted),
        symbol!("host_mem_set_shifted", sono_jit_mem_set_shifted),
        symbol!("host_eval", sono_jit_eval),
        symbol!("host_draw", sono_jit_draw),
    ]
}

/// Compile `pending` on several threads, then add the code to the module.
fn define_batch(
    module: &mut JITModule,
    pending: &mut Vec<(FuncId, cranelift_codegen::Context)>,
    spare: &mut Vec<cranelift_codegen::Context>,
    threads: usize,
) -> Result<u64> {
    let mut bytes = 0;
    let isa = module.isa();
    let share = pending.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let workers: Vec<_> = pending
            .chunks_mut(share)
            .map(|chunk| {
                scope.spawn(move || {
                    let mut control = ControlPlane::default();
                    for (_, context) in chunk {
                        context
                            .compile(isa, &mut control)
                            .map_err(|error| anyhow!("compile callbacks: {:?}", error.inner))?;
                    }
                    Ok::<_, anyhow::Error>(())
                })
            })
            .collect();
        workers.into_iter().try_for_each(|worker| {
            worker
                .join()
                .map_err(|_| anyhow!("compiler thread panicked"))?
        })
    })?;
    for (id, mut context) in pending.drain(..) {
        let code = context
            .compiled_code()
            .context("function was not compiled")?;
        let alignment = u64::from(code.buffer.min_alignment).max(16);
        let relocations: Vec<_> = code
            .buffer
            .relocs()
            .iter()
            .map(|relocation| ModuleReloc::from_mach_reloc(relocation, &context.func, id))
            .collect();
        bytes += code.code_buffer().len() as u64;
        module.define_function_bytes(id, alignment, code.code_buffer(), &relocations)?;
        module.clear_context(&mut context);
        spare.push(context);
    }
    Ok(bytes)
}

impl NativeProgram {
    pub(crate) fn compile(compiled: &CompiledWasmModule) -> Result<Self> {
        let parsed = parse(&compiled.wasm_bytes)?;
        check_call_depth(&parsed)?;

        let mut flags = settings::builder();
        for (name, value) in [
            ("opt_level", "speed"),
            ("is_pic", "false"),
            ("use_colocated_libcalls", "false"),
            ("enable_probestack", "true"),
            ("probestack_strategy", "inline"),
            ("enable_verifier", "false"),
        ] {
            flags.set(name, value)?;
        }
        let isa = cranelift_native::builder()
            .map_err(|error| anyhow!("{error}"))?
            .finish(settings::Flags::new(flags))?;
        let mut jit = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
        for (name, address) in host_symbols() {
            jit.symbol(name, address);
        }
        jit.symbol("bad_index", bad_index as *const u8);
        // Functions call each other directly, which reaches 2 GiB, so all of
        // them must come from one region. Native code is about 2.5 times the
        // size of the WebAssembly; running out is a compile error. Windows
        // commits the whole reservation, so it is sized to the module.
        let reserve = compiled.wasm_bytes.len() * 4 + (16 << 20);
        jit.memory_provider(Box::new(ArenaMemoryProvider::new_with_size(reserve)?));
        let mut module = JITModule::new(jit);
        let pointer = module.target_config().pointer_type();

        let signature = |module: &JITModule, ty: &FuncType, context: bool| -> Signature {
            let mut signature = module.make_signature();
            if context {
                signature.params.push(AbiParam::new(pointer));
                // Callbacks return `i32` and are called from Rust.
                if let (Some(convention), [types::F32]) = (HELPER_CALL, &ty.results[..]) {
                    signature.call_conv = convention;
                }
            }
            signature
                .params
                .extend(ty.params.iter().map(|&t| AbiParam::new(t)));
            signature
                .returns
                .extend(ty.results.iter().map(|&t| AbiParam::new(t)));
            signature
        };

        let mut ids = Vec::new();
        let mut signatures = Vec::new();
        for (name, ty) in &parsed.imports {
            let ty = parsed.types[*ty as usize].clone();
            let sig = signature(&module, &ty, false);
            ids.push(module.declare_function(name, Linkage::Import, &sig)?);
            signatures.push(ty);
        }
        for (index, ty) in parsed.functions.iter().enumerate() {
            let ty = parsed.types[*ty as usize].clone();
            let sig = signature(&module, &ty, true);
            ids.push(module.declare_function(&format!("f{index}"), Linkage::Local, &sig)?);
            signatures.push(ty);
        }

        // The function table, with one more entry for indices outside it.
        let table = module.declare_data("table", Linkage::Local, false, false)?;
        {
            let bad = FuncType {
                params: Vec::new(),
                results: vec![types::F32],
            };
            let sig = signature(&module, &bad, true);
            let bad = module.declare_function("bad_index", Linkage::Import, &sig)?;
            let mut data = DataDescription::new();
            data.define_zeroinit((parsed.elements.len() + 1) * pointer.bytes() as usize);
            data.set_align(u64::from(pointer.bytes()));
            for (slot, function) in parsed
                .elements
                .iter()
                .map(|&index| ids[index as usize])
                .chain(std::iter::once(bad))
                .enumerate()
            {
                let reference = module.declare_func_in_data(function, &mut data);
                data.write_function_addr(slot as u32 * pointer.bytes(), reference);
            }
            module.define_data(table, &data)?;
        }

        let mut globals = Globals {
            module,
            pointer,
            ids,
            signatures,
            table,
            table_len: parsed.elements.len(),
            definition_count: parsed.functions.len() as u32,
        };

        let globals_config = globals.module.target_config();
        let threads = std::thread::available_parallelism()
            .map_or(1, |count| count.get().saturating_sub(1).max(1));
        let mut pending = Vec::new();
        let mut spare: Vec<cranelift_codegen::Context> = Vec::new();
        let mut code_bytes = 0;
        let mut builder_context = FunctionBuilderContext::new();
        let imports = parsed.imports.len();
        for (index, body) in parsed.bodies.iter().enumerate() {
            let ty = globals.signatures[imports + index].clone();
            let mut context = spare.pop().unwrap_or_else(|| globals.module.make_context());
            context.func.signature = signature(&globals.module, &ty, true);
            let mut builder = FunctionBuilder::new(&mut context.func, &mut builder_context);
            let entry = builder.create_block();
            builder.append_block_params_for_function_params(entry);
            builder.switch_to_block(entry);
            let ctx = builder.block_params(entry)[0];

            let mut locals = Vec::new();
            for (parameter, &ty) in ty.params.iter().enumerate() {
                let variable = builder.declare_var(ty);
                let value = builder.block_params(entry)[parameter + 1];
                builder.def_var(variable, value);
                locals.push(variable);
            }
            for local in body.get_locals_reader()? {
                let (count, ty) = local?;
                let ty = native_type(ty)?;
                for _ in 0..count {
                    let variable = builder.declare_var(ty);
                    let zero = match ty {
                        types::F32 => builder.ins().f32const(0.0),
                        types::F64 => builder.ins().f64const(0.0),
                        _ => builder.ins().iconst(ty, 0),
                    };
                    builder.def_var(variable, zero);
                    locals.push(variable);
                }
            }

            let result = ty.results.first().copied();
            let mut translator = Translator {
                builder,
                globals: &mut globals,
                types: &parsed.types,
                ctx,
                stack: Vec::new(),
                control: Vec::new(),
                locals,
                callees: Default::default(),
                indirect: None,
                dead: None,
            };
            let end = translator.end_block(result);
            translator.control.push(Control {
                frame: Frame::Block,
                end,
                result,
                height: 0,
            });
            for operator in body.get_operators_reader()? {
                translator.operator(operator?)?;
            }
            let returned = translator.stack.clone();
            translator.builder.ins().return_(&returned);
            translator.builder.seal_all_blocks();
            translator.builder.finalize(globals_config);

            pending.push((globals.ids[imports + index], context));
            if pending.len() >= threads * 64 || imports + index + 1 == globals.ids.len() {
                code_bytes += define_batch(&mut globals.module, &mut pending, &mut spare, threads)?;
            }
        }

        let mut module = globals.module;
        module.finalize_definitions()?;
        let mut entries = Vec::new();
        for entry in compiled.report.entries.iter().filter(|e| e.fully_compiled) {
            let (_, index) = parsed
                .exports
                .iter()
                .find(|(name, _)| *name == entry.export_name)
                .context("missing export")?;
            let address = module.get_finalized_function(globals.ids[*index as usize]) as usize;
            if entries.len() <= entry.node_index {
                entries.resize(entry.node_index + 1, 0);
            }
            entries[entry.node_index] = address;
        }
        Ok(Self {
            module: Some(module),
            entries,
            code_bytes,
        })
    }

    /// The compiled form of the callback at `entry`, if it has one.
    /// Bytes of machine code, including the function table.
    pub(crate) fn code_bytes(&self) -> u64 {
        self.code_bytes
    }

    pub(crate) fn has_function(&self, entry: usize) -> bool {
        self.function(entry).is_some()
    }

    pub(super) fn function(&self, entry: usize) -> Option<extern "C" fn(*mut Ctx) -> i32> {
        let address = *self.entries.get(entry)?;
        // SAFETY: a non-zero entry is a finalized function of this signature,
        // alive as long as `self`.
        (address != 0).then(|| unsafe {
            core::mem::transmute::<usize, extern "C" fn(*mut Ctx) -> i32>(address)
        })
    }
}
