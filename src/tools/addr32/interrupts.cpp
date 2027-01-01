#include "llvm/Bitcode/BitcodeWriter.h"
#include "llvm/IR/CFG.h"
#include "llvm/IR/IRBuilder.h"
#include "llvm/IR/Verifier.h"
#include "llvm/IRReader/IRReader.h"
#include "llvm/Support/FileSystem.h"
#include "llvm/Support/SourceMgr.h"
#include <set>

int instrumentInterrupts(const char *input, const char *output) {
    llvm::LLVMContext context;
    llvm::SMDiagnostic diagnostic;
    auto module = llvm::parseIRFile(input, diagnostic, context);
    if (!module) {
        diagnostic.print("addr32", llvm::errs());
        return 1;
    }
    auto poll = module->getOrInsertFunction("pc_irq_poll", llvm::Type::getVoidTy(context));
    for (auto &function : *module) {
        if (function.isDeclaration())
            continue;
        std::set<llvm::BasicBlock *> seen, targets{&function.getEntryBlock()};
        for (auto &block : function) {
            seen.insert(&block);
            for (auto *next : llvm::successors(&block))
                if (seen.count(next))
                    targets.insert(next);
        }
        function.setMemoryEffects(llvm::MemoryEffects::unknown());
        function.removeFnAttr(llvm::Attribute::NoSync);
        function.removeFnAttr(llvm::Attribute::NoFree);
        function.removeFnAttr(llvm::Attribute::WillReturn);
        for (auto &block : function) {
            if (targets.count(&block))
                llvm::IRBuilder<>(&*block.getFirstInsertionPt()).CreateCall(poll);
        }
    }
    if (llvm::verifyModule(*module, &llvm::errs()))
        return 1;
    std::error_code error;
    llvm::raw_fd_ostream stream(output, error);
    if (error) {
        llvm::errs() << error.message() << "\n";
        return 1;
    }
    llvm::WriteBitcodeToFile(*module, stream);
    return 0;
}
