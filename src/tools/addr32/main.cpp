#include "clang/AST/ASTConsumer.h"
#include "clang/AST/ASTContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Frontend/CompilerInstance.h"
#include "clang/Frontend/FrontendAction.h"
#include "clang/Rewrite/Core/Rewriter.h"
#include "clang/Tooling/CommonOptionsParser.h"
#include "clang/Tooling/CompilationDatabase.h"
#include "clang/Tooling/Tooling.h"
#include "llvm/Support/FileSystem.h"
#include "llvm/Support/Path.h"
#include "llvm/Support/raw_ostream.h"

#include <map>
#include <set>
#include <string>
#include <tuple>
#include <vector>

using namespace clang;

namespace {

struct Options {
    std::string root;
    std::string out;
    std::string image;
    std::vector<std::string> symbols;
};

Options options;
std::string rootReal;
std::map<std::string, std::string> outputs;
std::set<std::tuple<std::string, unsigned, unsigned, std::string>> stops;

bool relativeToRoot(llvm::StringRef path, std::string &rel) {
    llvm::SmallString<256> real;
    if (llvm::sys::fs::real_path(path, real))
        return false;
    llvm::StringRef r = real;
    if (!r.starts_with(rootReal) || r.size() <= rootReal.size() || r[rootReal.size()] != '/')
        return false;
    rel = r.substr(rootReal.size() + 1).str();
    return true;
}

class Visitor : public RecursiveASTVisitor<Visitor> {
public:
    explicit Visitor(SourceManager &sm) : sm(sm) {}

    bool VisitCallExpr(CallExpr *call) {
        const FunctionDecl *fn = call->getDirectCallee();
        if (!fn || !fn->isImplicit() || fn->getBuiltinID())
            return true;
        SourceLocation loc = sm.getSpellingLoc(call->getBeginLoc());
        PresumedLoc p = sm.getPresumedLoc(loc);
        if (p.isInvalid())
            return true;
        std::string rel;
        if (!relativeToRoot(p.getFilename(), rel))
            rel = p.getFilename();
        stops.insert({rel, p.getLine(), p.getColumn(), fn->getNameAsString()});
        return true;
    }

private:
    SourceManager &sm;
};

class Consumer : public ASTConsumer {
public:
    explicit Consumer(CompilerInstance &ci) : ci(ci) {}

    void HandleTranslationUnit(ASTContext &ctx) override {
        SourceManager &sm = ci.getSourceManager();
        Visitor(sm).TraverseDecl(ctx.getTranslationUnitDecl());
        Rewriter rewriter(sm, ci.getLangOpts());
        for (unsigned i = 0; i < sm.local_sloc_entry_size(); ++i) {
            const SrcMgr::SLocEntry &entry = sm.getLocalSLocEntry(i);
            if (!entry.isFile())
                continue;
            FileID fid = sm.getFileID(SourceLocation::getFromRawEncoding(entry.getOffset()));
            OptionalFileEntryRef file = sm.getFileEntryRefForID(fid);
            if (!file)
                continue;
            std::string rel;
            if (!relativeToRoot(file->getName(), rel) || outputs.count(rel))
                continue;
            if (const llvm::RewriteBuffer *buf = rewriter.getRewriteBufferFor(fid))
                outputs[rel] = std::string(buf->begin(), buf->end());
            else
                outputs[rel] = sm.getBufferData(fid).str();
        }
    }

private:
    CompilerInstance &ci;
};

class Action : public ASTFrontendAction {
public:
    std::unique_ptr<ASTConsumer> CreateASTConsumer(CompilerInstance &ci, llvm::StringRef) override {
        return std::make_unique<Consumer>(ci);
    }
};

} // namespace

int main(int argc, char **argv) {
    std::vector<std::string> args;
    int i = 1;
    for (; i < argc && std::string(argv[i]) != "--"; ++i) {
        std::string a = argv[i];
        auto value = [&]() -> std::string {
            if (i + 1 >= argc) {
                llvm::errs() << "addr32: missing value for " << a << "\n";
                exit(2);
            }
            return argv[++i];
        };
        if (a == "--root")
            options.root = value();
        else if (a == "--out")
            options.out = value();
        else if (a == "--image")
            options.image = value();
        else if (a == "--symbols")
            options.symbols.push_back(value());
        else {
            llvm::errs() << "addr32: unknown option " << a << "\n";
            return 2;
        }
    }
    for (++i; i < argc; ++i)
        args.push_back(argv[i]);
    if (options.root.empty() || options.out.empty() || options.image.empty() || args.empty()) {
        llvm::errs() << "usage: addr32 --root DIR --out DIR --image NAME [--symbols TSV]... -- CLANG-ARGS SOURCE\n";
        return 2;
    }
    llvm::SmallString<256> real;
    if (llvm::sys::fs::real_path(options.root, real)) {
        llvm::errs() << "addr32: cannot resolve --root\n";
        return 2;
    }
    rootReal = real.str().str();

    std::string source = args.back();
    args.pop_back();
    llvm::SmallString<256> cwd;
    llvm::sys::fs::current_path(cwd);
    tooling::FixedCompilationDatabase db(cwd, args);
    tooling::ClangTool tool(db, {source});
    if (tool.run(tooling::newFrontendActionFactory<Action>().get()) != 0)
        return 1;

    if (!stops.empty()) {
        for (const auto &[file, line, col, name] : stops)
            llvm::errs() << file << ":" << line << ":" << col << ": addr32: implicit declaration of '" << name
                         << "'\n";
        return 1;
    }

    for (const auto &[rel, content] : outputs) {
        llvm::SmallString<256> path(options.out);
        llvm::sys::path::append(path, rel);
        auto existing = llvm::MemoryBuffer::getFile(path);
        if (existing && (*existing)->getBuffer() == content)
            continue;
        if (auto ec = llvm::sys::fs::create_directories(llvm::sys::path::parent_path(path))) {
            llvm::errs() << "addr32: " << ec.message() << "\n";
            return 1;
        }
        std::error_code ec;
        llvm::raw_fd_ostream os(path, ec, llvm::sys::fs::OF_None);
        if (ec) {
            llvm::errs() << "addr32: " << path << ": " << ec.message() << "\n";
            return 1;
        }
        os << content;
    }
    return 0;
}
