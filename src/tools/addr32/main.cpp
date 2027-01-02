#include "clang/AST/ASTConsumer.h"
#include "clang/AST/ASTContext.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Frontend/CompilerInstance.h"
#include "clang/Frontend/FrontendAction.h"
#include "clang/Lex/Lexer.h"
#include "clang/Lex/MacroInfo.h"
#include "clang/Lex/PPCallbacks.h"
#include "clang/Lex/Preprocessor.h"
#include "clang/Tooling/CommonOptionsParser.h"
#include "clang/Tooling/CompilationDatabase.h"
#include "clang/Tooling/Tooling.h"
#include "llvm/Support/FileSystem.h"
#include "llvm/Support/MemoryBuffer.h"
#include "llvm/Support/Path.h"
#include "llvm/Support/raw_ostream.h"

#include <algorithm>
#include <map>
#include <optional>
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
    std::string object;
    std::vector<std::string> symbols;
    std::string portSymbols;
    bool keepOutput = false;
    bool signatures = false;
};

Options options;

struct Sym {
    uint32_t addr;
    bool local, abs;
    std::string stem;
};

std::vector<std::map<std::string, std::vector<Sym>>> tables;
std::map<std::string, std::vector<Sym>> portTable;
std::map<std::string, std::string> portData;
std::string unitStem;
std::map<std::string, std::string> callPrototypes, definitions;

std::optional<uint32_t> lookupIn(const std::map<std::string, std::vector<Sym>> &table, const std::string &name) {
    auto it = table.find(name);
    if (it == table.end())
        return std::nullopt;
    std::vector<const Sym *> pool;
    bool anyDefined = false;
    for (const Sym &s : it->second)
        anyDefined |= !s.abs;
    for (const Sym &s : it->second)
        if ((!anyDefined || !s.abs) && !(s.local && !s.stem.empty() && s.stem != unitStem))
            pool.push_back(&s);
    if (pool.empty())
        return std::nullopt;
    if (pool.size() == 1)
        return pool[0]->addr;
    std::vector<const Sym *> mine, globals;
    for (const Sym *s : pool) {
        if (s->stem == unitStem)
            mine.push_back(s);
        if (!s->local)
            globals.push_back(s);
    }
    if (mine.size() == 1)
        return mine[0]->addr;
    if (globals.size() == 1)
        return globals[0]->addr;
    return std::nullopt;
}

std::optional<uint32_t> lookupSymbol(const std::string &name) {
    for (const auto &table : tables)
        if (auto a = lookupIn(table, name))
            return a;
    return lookupIn(portTable, name);
}

std::optional<uint32_t> portAddress(const std::string &name) {
    for (const auto &table : tables)
        if (lookupIn(table, name))
            return std::nullopt;
    return lookupIn(portTable, name);
}

bool loadSymbols(const std::string &path, bool port = false) {
    auto buf = llvm::MemoryBuffer::getFile(path);
    if (!buf)
        return false;
    std::map<std::string, std::vector<Sym>> table;
    llvm::SmallVector<llvm::StringRef, 0> lines;
    (*buf)->getBuffer().split(lines, '\n', -1, false);
    for (llvm::StringRef line : lines) {
        llvm::SmallVector<llvm::StringRef, 4> f;
        line.split(f, '\t');
        if (f.size() < 4)
            continue;
        uint32_t addr = 0;
        if (f[1].getAsInteger(16, addr))
            continue;
        table[f[0].str()].push_back({addr, f[2].contains('l'), f[2].contains('a'),
                                     f[3].empty() ? "" : llvm::sys::path::stem(f[3]).str()});
    }
    if (port)
        portTable = std::move(table);
    else
        tables.push_back(std::move(table));
    return true;
}

std::string hex(uint32_t addr) {
    char text[16];
    snprintf(text, sizeof text, "0x%08Xu", addr);
    return text;
}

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

void stopAt(SourceManager &sm, SourceLocation loc, const std::string &reason) {
    PresumedLoc p = sm.getPresumedLoc(sm.getExpansionLoc(loc));
    if (p.isInvalid()) {
        stops.insert({"<unknown>", 0, 0, reason});
        return;
    }
    std::string rel;
    if (!relativeToRoot(p.getFilename(), rel))
        rel = p.getFilename();
    stops.insert({rel, p.getLine(), p.getColumn(), reason});
}

struct Rec {
    unsigned fid;
    unsigned b, e;
    int kind;
    int role;
    std::string s1, s2;
    bool operator<(const Rec &o) const {
        return std::tie(fid, b, e, kind, role, s1, s2) < std::tie(o.fid, o.b, o.e, o.kind, o.role, o.s1, o.s2);
    }
    bool operator==(const Rec &o) const { return !(*this < o) && !(o < *this); }
};

struct Def {
    unsigned b, e;
    unsigned raw;
    std::string name;
};

struct Mapped {
    FileID fid;
    unsigned b = 0, e = 0;
    bool body = false;
    unsigned inst = 0;
    unsigned def = 0;
};

class Plumbing {
public:
    Plumbing(SourceManager &sm, const LangOptions &lo) : sm(sm), lo(lo) {}

    SourceManager &sm;
    const LangOptions &lo;
    std::map<unsigned, std::vector<Def>> defs;
    std::map<unsigned, std::set<unsigned>> expansions;
    std::map<unsigned, unsigned> invocationEnds; // file spelling of complete macro calls
    std::map<unsigned, std::string> defNames;
    std::map<unsigned, unsigned> identifierAliases; // expansion -> definition
    std::map<unsigned, std::set<Rec>> files;
    std::map<unsigned, std::map<unsigned, std::set<Rec>>> bodies;
    std::map<unsigned, bool> inRootCache;

    bool inRoot(FileID fid) {
        auto it = inRootCache.find(fid.getHashValue());
        if (it != inRootCache.end())
            return it->second;
        std::string rel;
        OptionalFileEntryRef file = sm.getFileEntryRefForID(fid);
        bool ok = file && relativeToRoot(file->getName(), rel);
        inRootCache[fid.getHashValue()] = ok;
        return ok;
    }

    struct Res {
        bool body;
        SourceLocation loc;
    };

    Res resolve(SourceLocation l) {
        while (l.isMacroID()) {
            if (sm.getSLocEntry(sm.getFileID(l)).getExpansion().isMacroArgExpansion())
                l = sm.getImmediateSpellingLoc(l);
            else
                return {true, l};
        }
        return {false, l};
    }

    unsigned endOffset(SourceLocation tokStart) {
        return sm.getFileOffset(tokStart) + Lexer::MeasureTokenLength(tokStart, sm, lo);
    }

    enum Result { Ok, Skip, Stop };

    Result map(SourceLocation bl, SourceLocation el, Mapped &m, std::string &why) {
        if (bl.isInvalid() || el.isInvalid()) {
            why = "invalid location";
            return Stop;
        }
        Res rb = resolve(bl), re = resolve(el);
        if (rb.body != re.body) {
            SourceLocation inBody = rb.body ? rb.loc : re.loc;
            why = "expression crosses a macro argument and its body of macro '" +
                  Lexer::getImmediateMacroNameForDiagnostics(inBody, sm, lo).str() + "'";
            return Stop;
        }
        if (!rb.body) {
            FileID f = sm.getFileID(rb.loc);
            if (f != sm.getFileID(re.loc)) {
                why = "expression spans several files";
                return Stop;
            }
            if (!inRoot(f))
                return Skip;
            m.fid = f;
            m.b = sm.getFileOffset(rb.loc);
            m.e = endOffset(re.loc);
            m.body = false;
            return Ok;
        }
        FileID ib = sm.getFileID(rb.loc), ie = sm.getFileID(re.loc);
        if (ib != ie) {
            why = "expression crosses several macro expansions, from macro '" +
                  Lexer::getImmediateMacroNameForDiagnostics(rb.loc, sm, lo).str() + "' to macro '" +
                  Lexer::getImmediateMacroNameForDiagnostics(re.loc, sm, lo).str() + "'";
            return Stop;
        }
        SourceLocation sb = sm.getSpellingLoc(rb.loc), se = sm.getSpellingLoc(re.loc);
        if (sb.isFileID() == false || se.isFileID() == false) {
            why = "expression built by token pasting";
            return Stop;
        }
        FileID f = sm.getFileID(sb);
        if (f != sm.getFileID(se)) {
            why = "macro body spans several files";
            return Stop;
        }
        if (!inRoot(f))
            return Skip;
        m.fid = f;
        m.b = sm.getFileOffset(sb);
        m.e = endOffset(se);
        m.body = true;
        m.inst = sm.getSLocEntry(ib).getExpansion().getExpansionLocStart().getRawEncoding();
        auto it = defs.find(f.getHashValue());
        m.def = 0;
        if (it != defs.end())
            for (const Def &d : it->second)
                if (m.b >= d.b && m.b < d.e) {
                    m.def = d.raw;
                    break;
                }
        if (!m.def) {
            why = "macro body outside a known #define";
            return Stop;
        }
        return Ok;
    }

    void add(const Mapped &m, Rec r, SourceLocation at) {
        r.fid = m.fid.getHashValue();
        r.b = m.b;
        r.e = m.e;
        if (m.body) {
            bodies[m.def][m.inst].insert(r);
            return;
        }
        insertFile(r, at);
    }

    void insertFile(const Rec &r, SourceLocation at) {
        auto &set = files[r.fid];
        for (const Rec &o : set)
            if (o.b == r.b && o.e == r.e && o.kind == r.kind && (r.kind == 1 || o.role == r.role) && !(o == r)) {
                stopAt(sm, at, "the same location receives different edits");
                return;
            }
        set.insert(r);
    }

    std::string lineOf(unsigned raw) {
        PresumedLoc p = sm.getPresumedLoc(sm.getExpansionLoc(SourceLocation::getFromRawEncoding(raw)));
        std::string rel;
        if (p.isInvalid())
            return "?";
        if (!relativeToRoot(p.getFilename(), rel))
            rel = p.getFilename();
        return rel + ":" + std::to_string(p.getLine());
    }

    // A removed initializer or folded array bound no longer uses its macros.
    // Partial replacements and wrappers still require consistent body edits.
    bool replacedInvocation(unsigned raw) const {
        auto end = invocationEnds.find(raw);
        if (end == invocationEnds.end())
            return false;
        auto loc = SourceLocation::getFromRawEncoding(raw);
        auto edits = files.find(sm.getFileID(loc).getHashValue());
        if (edits == files.end())
            return false;
        unsigned begin = sm.getFileOffset(loc);
        for (const Rec &r : edits->second) {
            if (r.b > begin)
                break;
            if (r.kind == 1 && r.e >= end->second)
                return true;
        }
        return false;
    }

    void finish() {
        for (auto &[def, insts] : bodies) {
            std::set<unsigned> all = expansions[def];
            for (auto &[inst, recs] : insts)
                all.insert(inst);
            const std::set<Rec> *base = nullptr;
            unsigned baseInst = 0;
            static const std::set<Rec> empty;
            bool bad = false;
            for (unsigned inst : all) {
                auto it = insts.find(inst);
                if (it == insts.end() && replacedInvocation(inst))
                    continue;
                const std::set<Rec> &cur = it == insts.end() ? empty : it->second;
                if (!base) {
                    base = &cur;
                    baseInst = inst;
                } else if (!(cur == *base)) {
                    stopAt(sm, SourceLocation::getFromRawEncoding(def),
                           "macro '" + defNames[def] + "' needs different edits in its expansions at " +
                               lineOf(baseInst) + " and " + lineOf(inst));
                    bad = true;
                    break;
                }
            }
            if (bad || !base)
                continue;
            for (const Rec &r : *base)
                insertFile(r, SourceLocation::getFromRawEncoding(def));
        }
    }

    std::string apply(FileID fid, llvm::StringRef text) {
        auto it = files.find(fid.getHashValue());
        if (it == files.end())
            return text.str();
        std::vector<Rec> repls, wraps;
        for (const Rec &r : it->second)
            (r.kind == 1 ? repls : wraps).push_back(r);
        std::sort(repls.begin(), repls.end(), [](const Rec &a, const Rec &b) {
            return a.b != b.b ? a.b < b.b : a.e > b.e;
        });
        std::vector<Rec> keep;
        for (const Rec &r : repls) {
            if (!keep.empty()) {
                const Rec &k = keep.back();
                if (r.b >= k.b && r.e <= k.e)
                    continue;
                if (r.b < k.e) {
                    stopAt(sm, sm.getLocForStartOfFile(fid).getLocWithOffset(r.b), "overlapping edits");
                    return text.str();
                }
            }
            keep.push_back(r);
        }
        auto insideRepl = [&](const Rec &w) {
            for (const Rec &k : keep) {
                if (k.b > w.e)
                    break;
                if (w.b >= k.b && w.e <= k.e && !(w.b == k.b && w.e == k.e))
                    return true;
                if ((w.b > k.b && w.b < k.e) || (w.e > k.b && w.e < k.e))
                    return true;
            }
            return false;
        };
        struct Event {
            unsigned pos;
            int cls;
            long k1, k2;
            std::string text;
            unsigned end;
        };
        std::vector<Event> events;
        long seq = 0;
        std::sort(wraps.begin(), wraps.end(), [](const Rec &a, const Rec &b) {
            return std::tie(a.b, b.e, a.role) < std::tie(b.b, a.e, b.role);
        });
        for (const Rec &w : wraps) {
            if (insideRepl(w))
                continue;
            ++seq;
            events.push_back({w.b, 1, -(long)w.e, seq, w.s1, 0});
            events.push_back({w.e, 0, -(long)w.b, -seq, w.s2, 0});
        }
        for (const Rec &k : keep)
            events.push_back({k.b, 2, 0, 0, k.s1, k.e});
        std::stable_sort(events.begin(), events.end(), [](const Event &a, const Event &b) {
            return std::tie(a.pos, a.cls, a.k1, a.k2) < std::tie(b.pos, b.cls, b.k1, b.k2);
        });
        std::string out;
        unsigned cursor = 0;
        for (const Event &ev : events) {
            if (ev.pos < cursor)
                continue;
            out.append(text.substr(cursor, ev.pos - cursor));
            cursor = ev.pos;
            out += ev.text;
            if (ev.cls == 2)
                cursor = ev.end;
        }
        out.append(text.substr(cursor));
        return out;
    }
};

class PP : public PPCallbacks {
public:
    explicit PP(Plumbing &pl) : pl(pl) {}

    void MacroDefined(const Token &name, const MacroDirective *md) override {
        const MacroInfo *mi = md->getMacroInfo();
        SourceLocation b = mi->getDefinitionLoc(), e = mi->getDefinitionEndLoc();
        if (b.isInvalid() || !b.isFileID() || !e.isFileID())
            return;
        unsigned begin = pl.sm.getFileOffset(b);
        unsigned end = pl.sm.getFileOffset(e) + Lexer::MeasureTokenLength(e, pl.sm, pl.lo);
        if (end < begin)
            return;
        pl.defs[pl.sm.getFileID(b).getHashValue()].push_back(
            {begin, end, b.getRawEncoding(), name.getIdentifierInfo()->getName().str()});
        pl.defNames[b.getRawEncoding()] = name.getIdentifierInfo()->getName().str();
    }

    void MacroExpands(const Token &, const MacroDefinition &md, SourceRange range, const MacroArgs *) override {
        const MacroInfo *mi = md.getMacroInfo();
        if (!mi)
            return;
        if (range.getBegin().isFileID() && !mi->isFunctionLike() && mi->getNumTokens() == 1 &&
            mi->tokens().front().is(tok::identifier))
            pl.identifierAliases[range.getBegin().getRawEncoding()] = mi->getDefinitionLoc().getRawEncoding();
        if (range.getBegin().isFileID() && range.getEnd().isFileID() &&
            pl.sm.getFileID(range.getBegin()) == pl.sm.getFileID(range.getEnd()))
            pl.invocationEnds[range.getBegin().getRawEncoding()] = pl.endOffset(range.getEnd());
        pl.expansions[mi->getDefinitionLoc().getRawEncoding()].insert(range.getBegin().getRawEncoding());
    }

private:
    Plumbing &pl;
};

enum Want { Raw, Low, Int };

bool isFnPtr(QualType t) { return t->isPointerType() && t->getPointeeType()->isFunctionType(); }
bool isDataPtr(QualType t) { return t->isPointerType() && !t->getPointeeType()->isFunctionType(); }

class AddrVisitor : public RecursiveASTVisitor<AddrVisitor> {
public:
    std::set<const VarDecl *> taken;
    bool VisitUnaryOperator(UnaryOperator *u) {
        if (u->getOpcode() != UO_AddrOf)
            return true;
        const Expr *e = u->getSubExpr()->IgnoreParens();
        if (auto *d = dyn_cast<DeclRefExpr>(e))
            if (auto *v = dyn_cast<VarDecl>(d->getDecl()))
                taken.insert(v);
        return true;
    }
};

class Visitor : public RecursiveASTVisitor<Visitor> {
public:
    Visitor(ASTContext &ctx, Plumbing &pl, std::set<const VarDecl *> taken)
        : ctx(ctx), sm(ctx.getSourceManager()), pl(pl), taken(std::move(taken)), policy(ctx.getLangOpts()) {
        policy.AnonymousTagLocations = false;
        policy.SuppressScope = true;
        TypedefDecl *td = TypedefDecl::Create(ctx, ctx.getTranslationUnitDecl(), SourceLocation(), SourceLocation(),
                                              &ctx.Idents.get("uint32_t"),
                                              ctx.getTrivialTypeSourceInfo(ctx.UnsignedIntTy));
        u32 = ctx.getTypedefType(ElaboratedTypeKeyword::None, std::nullopt, td);
    }

    ASTContext &ctx;
    SourceManager &sm;
    Plumbing &pl;
    std::set<const VarDecl *> taken;
    PrintingPolicy policy;
    QualType u32;
    std::set<const Stmt *> handled;
    std::vector<const DeclaratorDecl *> decls;
    std::vector<const TagDecl *> tags;
    std::set<std::pair<unsigned, unsigned>> directDone;

    bool shouldVisitImplicitCode() const { return false; }

    std::set<const Stmt *> dropped;

    bool TraverseStmt(Stmt *s, DataRecursionQueue *queue = nullptr) {
        if (s && dropped.count(s))
            return true;
        return RecursiveASTVisitor::TraverseStmt(s, queue);
    }

    bool dataTraverseStmtPre(Stmt *s) {
        if (dropped.count(s))
            return false;
        // Resolve the original bound before adapting pointer elements to 32-bit words.
        auto *expr = dyn_cast<ParenExpr>(s);
        auto loc = s->getBeginLoc();
        if (expr && loc.isMacroID() && Lexer::getImmediateMacroName(loc, sm, pl.lo) == "ARRAY_SIZE") {
            auto range = sm.getImmediateExpansionRange(loc);
            Expr::EvalResult value;
            if (range.getBegin().isFileID() && expr->EvaluateAsInt(value, ctx)) {
                replace(range.getBegin(), range.getEnd(), std::to_string(value.Val.getInt().getSExtValue()));
                return false;
            }
        }
        return true;
    }

    QualType mapT(QualType q, bool mem, bool longs) {
        if (const ArrayType *at = ctx.getAsArrayType(q)) {
            QualType el = mapT(at->getElementType(), true, longs);
            if (ctx.hasSameType(el, at->getElementType()))
                return q;
            QualType r;
            if (auto *ca = dyn_cast<ConstantArrayType>(at))
                r = ctx.getConstantArrayType(el, ca->getSize(), nullptr, ArraySizeModifier::Normal, 0);
            else
                r = ctx.getIncompleteArrayType(el, ArraySizeModifier::Normal, 0);
            return ctx.getQualifiedType(r, q.getQualifiers());
        }
        if (q->isPointerType()) {
            Qualifiers quals = q.getLocalQualifiers();
            QualType pt = q->getPointeeType();
            if (mem || pt->isFunctionType())
                return ctx.getQualifiedType(u32, quals);
            QualType np = mapT(pt, true, longs);
            if (ctx.hasSameType(np, pt))
                return q;
            return ctx.getQualifiedType(ctx.getPointerType(np), quals);
        }
        if (longs)
            if (const auto *bt = dyn_cast<BuiltinType>(q.getTypePtr())) {
                if (bt->getKind() == BuiltinType::Long)
                    return ctx.getQualifiedType(ctx.IntTy, q.getLocalQualifiers());
                if (bt->getKind() == BuiltinType::ULong)
                    return ctx.getQualifiedType(ctx.UnsignedIntTy, q.getLocalQualifiers());
            }
        return q;
    }

    std::string typeText(QualType q, const std::string &name = "") {
        std::string s;
        llvm::raw_string_ostream os(s);
        q.print(os, policy, name);
        return os.str();
    }

    static bool unnameable(const std::string &s) {
        return s.find("(unnamed") != std::string::npos || s.find("(anonymous") != std::string::npos;
    }

    bool storedVar(const VarDecl *v) {
        return v->hasGlobalStorage() || v->getType()->isArrayType() || taken.count(v);
    }

    bool stored(const Expr *e) {
        e = e->IgnoreParens();
        if (auto *d = dyn_cast<DeclRefExpr>(e)) {
            auto *v = dyn_cast<VarDecl>(d->getDecl());
            return v && storedVar(v);
        }
        if (isa<MemberExpr>(e) || isa<ArraySubscriptExpr>(e) || isa<CompoundLiteralExpr>(e))
            return true;
        if (auto *u = dyn_cast<UnaryOperator>(e))
            return u->getOpcode() == UO_Deref;
        return false;
    }

    std::optional<uint32_t> psxVar(const VarDecl *v) {
        if (isa<ParmVarDecl>(v) || !v->hasGlobalStorage())
            return std::nullopt;
        return lookupSymbol(v->getName().str());
    }

    std::optional<uint32_t> portVar(const VarDecl *v) {
        if (isa<ParmVarDecl>(v) || !v->hasGlobalStorage())
            return std::nullopt;
        return portAddress(v->getName().str());
    }

    bool portDefinition(const VarDecl *v) {
        return portVar(v) && v->isThisDeclarationADefinition() != VarDecl::DeclarationOnly &&
               (v->hasInit() || !v->getDefinition());
    }

    bool dropsInit(const VarDecl *v) { return v->hasInit() && psxVar(v) && !portVar(v); }

    bool rewritesDefinition(const VarDecl *v) {
        if (portVar(v))
            return portDefinition(v);
        return psxVar(v) && (v->hasInit() || v->getStorageClass() == SC_None);
    }

    const VarDecl *baseVar(const Expr *e) {
        while (true) {
            e = e->IgnoreParenImpCasts();
            if (auto *m = dyn_cast<MemberExpr>(e)) {
                if (m->isArrow())
                    return nullptr;
                e = m->getBase();
            } else if (auto *a = dyn_cast<ArraySubscriptExpr>(e)) {
                if (!a->getBase()->IgnoreParenImpCasts()->getType()->isArrayType())
                    return nullptr;
                e = a->getBase();
            } else if (auto *d = dyn_cast<DeclRefExpr>(e))
                return dyn_cast<VarDecl>(d->getDecl());
            else
                return nullptr;
        }
    }

    std::set<const DeclRefExpr *> constants;

    std::optional<uint32_t> constantAddress(const Expr *root) {
        const Expr *x = root->IgnoreParens();
        if (auto *u = dyn_cast<UnaryOperator>(x)) {
            if (u->getOpcode() != UO_AddrOf)
                return std::nullopt;
            x = u->getSubExpr()->IgnoreParens();
        } else if (!x->getType()->isArrayType())
            return std::nullopt;
        if (auto *d = dyn_cast<DeclRefExpr>(x))
            if (auto *v = dyn_cast<VarDecl>(d->getDecl()))
                if (auto addr = psxVar(v)) {
                    constants.insert(d);
                    return addr;
                }
        return std::nullopt;
    }

    void nativeStored(const Expr *root) {
        const Expr *x = root;
        while (true) {
            x = x->IgnoreParenImpCasts();
            auto *c = dyn_cast<CStyleCastExpr>(x);
            if (c && (c->getCastKind() == CK_BitCast || c->getCastKind() == CK_NoOp))
                x = c->getSubExpr();
            else
                break;
        }
        if (isa<StringLiteral>(x)) {
            stopAt(sm, x->getBeginLoc(), "address of a string literal stored in program memory");
            return;
        }
        if (auto *call = dyn_cast<CallExpr>(x)) {
            const FunctionDecl *fn = call->getDirectCallee();
            std::string name = fn ? fn->getNameAsString() : "";
            if (name == "pc_cap_translate" || name == "pc_text_translate" || name == "pc_text_for_face" ||
                llvm::StringRef(name).starts_with("pc_options_"))
                stopAt(sm, x->getBeginLoc(), "native address from '" + name + "' stored in program memory");
            return;
        }
        const Expr *base = nullptr;
        if (auto *u = dyn_cast<UnaryOperator>(x)) {
            if (u->getOpcode() == UO_AddrOf)
                base = u->getSubExpr();
        } else if (x->getType()->isArrayType())
            base = x;
        if (!base)
            return;
        const VarDecl *v = baseVar(base);
        if (v && v->hasGlobalStorage() && !isa<ParmVarDecl>(v) && !psxVar(v))
            stopAt(sm, x->getBeginLoc(),
                   "address of variable '" + v->getName().str() + "' without a PSX symbol stored in program memory");
    }

    bool rawProducer(const Expr *e) {
        if (!isDataPtr(e->getType()))
            return false;
        if (auto *c = dyn_cast<ImplicitCastExpr>(e))
            return c->getCastKind() == CK_LValueToRValue && stored(c->getSubExpr());
        if (auto *b = dyn_cast<BinaryOperator>(e))
            return b->isAssignmentOp() && stored(b->getLHS());
        if (auto *u = dyn_cast<UnaryOperator>(e))
            return u->isIncrementDecrementOp() && stored(u->getSubExpr());
        return false;
    }

    bool used(const Stmt *s) {
        for (auto p : ctx.getParents(*s)) {
            if (p.get<Expr>() || p.get<ReturnStmt>() || p.get<VarDecl>() || p.get<InitListExpr>())
                return true;
        }
        return false;
    }

    SourceLocation first(const Expr *e) { return e->getBeginLoc(); }
    SourceLocation last(const Expr *e) { return e->getEndLoc(); }

    bool ready(SourceLocation b, SourceLocation e, Mapped &m) {
        std::string why;
        auto r = pl.map(b, e, m, why);
        if (r == Plumbing::Stop)
            stopAt(sm, b, why);
        return r == Plumbing::Ok;
    }

    void wrapExpr(const Expr *e, int role, const std::string &prefix, const std::string &suffix) {
        Mapped m;
        // A complete macro invocation may form one end of a larger expression.
        // Only wrap the source spelling if Clang can map both boundaries exactly.
        SourceLocation b = first(e), end = last(e);
        if (b.isMacroID() != end.isMacroID()) {
            auto range = Lexer::makeFileCharRange(CharSourceRange::getTokenRange(b, end), sm, pl.lo);
            if (range.isValid() && range.isCharRange() && pl.inRoot(sm.getFileID(range.getBegin()))) {
                m.fid = sm.getFileID(range.getBegin());
                m.b = sm.getFileOffset(range.getBegin());
                m.e = sm.getFileOffset(range.getEnd());
                m.body = false;
                pl.add(m, {0, 0, 0, 0, role, prefix, suffix}, b);
                return;
            }
        }
        if (!ready(b, end, m))
            return;
        pl.add(m, {0, 0, 0, 0, role, prefix, suffix}, b);
    }

    void replace(SourceLocation b, SourceLocation e, const std::string &text) {
        Mapped m;
        if (!ready(b, e, m))
            return;
        pl.add(m, {0, 0, 0, 1, 0, text, ""}, b);
    }

    bool pointerCastParent(const Stmt *n) {
        while (true) {
            const Stmt *parent = nullptr;
            for (auto p : ctx.getParents(*n))
                if (const Stmt *st = p.get<Stmt>()) {
                    parent = st;
                    break;
                }
            if (!parent)
                return false;
            if (isa<ParenExpr>(parent)) {
                n = parent;
                continue;
            }
            if (auto *c = dyn_cast<CastExpr>(parent))
                return (c->getCastKind() == CK_BitCast || c->getCastKind() == CK_NoOp) && c->getType()->isPointerType();
            return false;
        }
    }

    void wrapNative(const Expr *n) {
        QualType t = mapT(n->getType(), false, true);
        std::string text = typeText(t);
        if (pointerCastParent(n)) {
            wrapExpr(n, 0, "pc_ptr(", ")");
            return;
        }
        if (unnameable(text)) {
            stopAt(sm, n->getBeginLoc(), "pointer to a type without a name");
            return;
        }
        wrapExpr(n, 0, "((" + text + ")pc_ptr(", "))");
    }

    void useAs(const Expr *e, Want w) {
        const Expr *root = e;
        while (true) {
            handled.insert(root);
            if (auto *p = dyn_cast<ParenExpr>(root)) {
                root = p->getSubExpr();
                continue;
            }
            if (auto *c = dyn_cast<ImplicitCastExpr>(root)) {
                switch (c->getCastKind()) {
                case CK_NoOp:
                case CK_BitCast:
                case CK_FunctionToPointerDecay:
                case CK_ArrayToPointerDecay:
                case CK_NullToPointer:
                    root = c->getSubExpr();
                    continue;
                default:
                    break;
                }
            }
            break;
        }
        if (isFnPtr(e->getType()))
            return;
        if (e->isNullPointerConstant(ctx, Expr::NPC_ValueDependentIsNull))
            return;
        if (auto addr = constantAddress(root)) {
            const Expr *top = e->IgnoreImplicit();
            replace(top->getBeginLoc(), top->getEndLoc(), hex(*addr));
            return;
        }
        if (w == Raw)
            nativeStored(root);
        if (rawProducer(root))
            return;
        if (auto *c = dyn_cast<ImplicitCastExpr>(root))
            if (c->getCastKind() == CK_IntegralToPointer)
                return;
        const Expr *top = e->IgnoreImplicit();
        if (w == Low)
            wrapExpr(top, 0, "pc_low(", ")");
        else
            wrapExpr(top, 0, "pc_addr(", ")");
    }

    static std::string sizeOf(ASTContext &ctx, QualType pointee) {
        if (pointee->isVoidType() || pointee->isFunctionType())
            return "1";
        return std::to_string(ctx.getTypeSizeInChars(pointee).getQuantity());
    }

    void condition(const Expr *e) {
        if (e && e->getType()->isPointerType())
            useAs(e, Low);
    }

    bool VisitConditionalOperator(ConditionalOperator *c) {
        condition(c->getCond());
        return true;
    }
    bool VisitIfStmt(IfStmt *s) {
        condition(s->getCond());
        return true;
    }
    bool VisitWhileStmt(WhileStmt *s) {
        condition(s->getCond());
        return true;
    }
    bool VisitDoStmt(DoStmt *s) {
        condition(s->getCond());
        return true;
    }
    bool VisitForStmt(ForStmt *s) {
        condition(s->getCond());
        return true;
    }

    bool VisitUnaryOperator(UnaryOperator *u) {
        if (u->getOpcode() == UO_LNot)
            condition(u->getSubExpr());
        if (u->getOpcode() == UO_Deref && isFnPtr(u->getSubExpr()->getType()))
            replace(u->getOperatorLoc(), u->getOperatorLoc(), "");
        if (u->getOpcode() == UO_AddrOf)
            if (auto *d = dyn_cast<DeclRefExpr>(u->getSubExpr()->IgnoreParens()))
                if (auto *fn = dyn_cast<FunctionDecl>(d->getDecl()))
                    functionConstant(u->getBeginLoc(), u->getEndLoc(), fn);
        if (u->isIncrementDecrementOp() && u->getType()->isPointerType()) {
            if (stored(u->getSubExpr())) {
                std::string size = sizeOf(ctx, u->getType()->getPointeeType());
                bool inc = u->isIncrementOp();
                bool val = used(u);
                std::string sign = inc ? "" : "-";
                SourceLocation op = u->getOperatorLoc();
                if (u->isPrefix()) {
                    if (val) {
                        replace(op, op, "(");
                        wrapExpr(u, 1, "", std::string(inc ? " += " : " -= ") + size + ")");
                    } else {
                        replace(op, op, "");
                        wrapExpr(u->getSubExpr(), 1, "", std::string(inc ? " += " : " -= ") + size);
                    }
                } else if (val) {
                    replace(op, op, "");
                    wrapExpr(u, 1, "pc_post_add(&", ", " + sign + size + ")");
                } else {
                    replace(op, op, std::string(inc ? " += " : " -= ") + size);
                }
            }
            if (rawProducer(u) && used(u) && !handled.count(u))
                wrapNative(u);
        }
        return true;
    }

    bool VisitBinaryOperator(BinaryOperator *b) {
        BinaryOperatorKind k = b->getOpcode();
        if (b->isAssignmentOp() && b->getLHS()->getType()->isPointerType()) {
            bool st = stored(b->getLHS());
            if (k == BO_Assign && st)
                useAs(b->getRHS(), Raw);
            if ((k == BO_AddAssign || k == BO_SubAssign) && st) {
                std::string size = sizeOf(ctx, b->getLHS()->getType()->getPointeeType());
                if (size != "1")
                    wrapExpr(b->getRHS(), 1, "(", ") * " + size);
            }
            if (st && used(b) && !handled.count(b) && isDataPtr(b->getLHS()->getType()))
                wrapNative(b);
        } else if (k == BO_LAnd || k == BO_LOr) {
            condition(b->getLHS());
            condition(b->getRHS());
        } else if (b->isComparisonOp()) {
            for (const Expr *o : {b->getLHS(), b->getRHS()})
                if (o->getType()->isPointerType())
                    useAs(o, Low);
        }
        return true;
    }

    bool VisitCastExpr(CastExpr *c) {
        switch (c->getCastKind()) {
        case CK_PointerToBoolean:
            useAs(c->getSubExpr(), Low);
            break;
        case CK_PointerToIntegral: {
            Expr::EvalResult constant;
            if (!c->EvaluateAsInt(constant, ctx))
                useAs(c->getSubExpr(), Int);
            break;
        }
        case CK_BitCast:
            if (isFnPtr(c->getType()) != isFnPtr(c->getSubExpr()->getType()))
                stopAt(sm, c->getBeginLoc(), "conversion between a function pointer and a data pointer");
            break;
        case CK_IntegralToPointer: {
            if (isFnPtr(c->getType()))
                break;
            const Expr *sub = c->getSubExpr();
            if (isa<ImplicitCastExpr>(c) && handled.count(c))
                break;
            if (sub->isNullPointerConstant(ctx, Expr::NPC_ValueDependentIsNull))
                break;
            wrapExpr(sub->IgnoreImplicit(), 0, "pc_ptr(", ")");
            break;
        }
        case CK_LValueToRValue:
            if (rawProducer(c) && !handled.count(c))
                wrapNative(c);
            break;
        default:
            break;
        }
        return true;
    }

    void functionConstant(SourceLocation b, SourceLocation e, const FunctionDecl *fn) {
        auto addr = lookupSymbol(fn->getNameAsString());
        if (!addr) {
            stopAt(sm, b, "function '" + fn->getNameAsString() + "' used as a value has no PSX symbol");
            return;
        }
        replace(b, e, hex(*addr));
    }

    bool directCallee(const DeclRefExpr *d) {
        const Stmt *n = d;
        while (true) {
            const Stmt *parent = nullptr;
            for (auto p : ctx.getParents(*n))
                if (const Stmt *st = p.get<Stmt>()) {
                    parent = st;
                    break;
                }
            if (!parent)
                return false;
            if (isa<ParenExpr>(parent) || isa<ImplicitCastExpr>(parent)) {
                n = parent;
                continue;
            }
            auto *call = dyn_cast<CallExpr>(parent);
            return call && call->getCallee() == n;
        }
    }

    bool addressOfParent(const Stmt *n) {
        while (true) {
            const Stmt *parent = nullptr;
            for (auto p : ctx.getParents(*n))
                if (const Stmt *st = p.get<Stmt>()) {
                    parent = st;
                    break;
                }
            if (!parent)
                return false;
            if (isa<ParenExpr>(parent)) {
                n = parent;
                continue;
            }
            auto *u = dyn_cast<UnaryOperator>(parent);
            return u && u->getOpcode() == UO_AddrOf;
        }
    }

    bool VisitDeclRefExpr(DeclRefExpr *d) {
        // DEFINE_ALIAS uses the same identifier for typeof and assembler spelling.
        auto loc = d->getBeginLoc();
        if (loc.isMacroID() && Lexer::getImmediateMacroName(loc, sm, pl.lo) == "DEFINE_ALIAS")
            return true;
        if (auto *fn = dyn_cast<FunctionDecl>(d->getDecl())) {
            if (!directCallee(d) && !addressOfParent(d))
                functionConstant(d->getBeginLoc(), d->getEndLoc(), fn);
            return true;
        }
        auto *v = dyn_cast<VarDecl>(d->getDecl());
        if (!v)
            return true;
        if (!psxVar(v) || constants.count(d))
            return true;
        std::string name = v->getName().str();
        replace(d->getBeginLoc(), d->getEndLoc(), "(*(__typeof__(" + name + ")*)pc_ptr(" + hex(*psxVar(v)) + "))");
        return true;
    }

    static std::string callCode(ASTContext &ctx, QualType t, std::string &ctype) {
        if (t->isVoidType()) {
            ctype = "void";
            return "v";
        }
        if (isFnPtr(t)) {
            ctype = "uint32_t";
            return "u32";
        }
        if (t->isPointerType()) {
            ctype = "void*";
            return "p";
        }
        if (t->isRealFloatingType()) {
            ctype = ctx.getTypeSize(t) == 32 ? "float" : "double";
            return ctx.getTypeSize(t) == 32 ? "f" : "d";
        }
        if (t->isIntegralOrEnumerationType()) {
            unsigned bits = ctx.getTypeSize(t);
            bool sign = t->isSignedIntegerOrEnumerationType();
            if (bits == 64) {
                ctype = "int64_t";
                return "i64";
            }
            if (bits == 8 || bits == 16 || bits == 32) {
                ctype = std::string(sign ? "int" : "uint") + std::to_string(bits) + "_t";
                return std::string(sign ? "i" : "u") + std::to_string(bits);
            }
        }
        return "";
    }

    bool VisitCallExpr(CallExpr *call) {
        const Expr *callee = call->getCallee();
        if (auto *d = dyn_cast<DeclRefExpr>(callee->IgnoreParenImpCasts())) {
            if (const auto *fn = dyn_cast<FunctionDecl>(d->getDecl())) {
                // The message ABI carries a window address in each pointer payload.
                const auto name = fn->getName();
                if (call->getNumArgs() == 4 && (name == "TASK_MESSAGE_DISPATCH_POINTER" ||
                    name == "TASK_MESSAGE_DISPATCH_SECOND_POINTER" || name == "TASK_MESSAGE_DISPATCH_POINTERS")) {
                    for (unsigned i = 2; i < 4; ++i) {
                        const Expr *arg = call->getArg(i);
                        if (!arg->getType()->isPointerType())
                            continue;
                        nativeStored(arg);
                        const Expr *base = arg->IgnoreParenCasts();
                        if (const auto *op = dyn_cast<UnaryOperator>(base)) {
                            if (op->getOpcode() != UO_AddrOf)
                                continue;
                            base = op->getSubExpr();
                        } else if (!base->getType()->isArrayType())
                            continue;
                        if (const auto *var = baseVar(base); var && var->hasLocalStorage())
                            stopAt(sm, arg->getBeginLoc(), "stack address in message payload: " + var->getNameAsString());
                    }
                }
                return true;
            }
        }
        QualType ct = callee->getType();
        if (!isFnPtr(ct))
            return true;
        SourceLocation at = call->getBeginLoc();
        const FunctionType *ft = ct->getPointeeType()->getAs<FunctionType>();
        auto *proto = dyn_cast<FunctionProtoType>(ft);
        if (!proto) {
            stopAt(sm, at, "indirect call without a prototype");
            return true;
        }
        if (proto->isVariadic()) {
            stopAt(sm, at, "indirect call to a variadic function");
            return true;
        }
        if (proto->getNumParams() != call->getNumArgs()) {
            stopAt(sm, at, "indirect call whose arguments do not match the prototype");
            return true;
        }
        std::string ctype, retType;
        std::string name = "pc_call_" + callCode(ctx, proto->getReturnType(), retType);
        if (name == "pc_call_") {
            stopAt(sm, at, "indirect call returning an unsupported type");
            return true;
        }
        std::string params = "uint32_t fn", types, args;
        for (unsigned i = 0; i < proto->getNumParams(); ++i) {
            std::string code = callCode(ctx, proto->getParamType(i), ctype);
            if (code.empty()) {
                stopAt(sm, at, "indirect call with an unsupported argument type");
                return true;
            }
            name += "_" + code;
            types += (i ? ", " : "") + ctype;
            args += std::string(i ? ", a" : "a") + std::to_string(i + 1);
            params += ", " + ctype + " a" + std::to_string(i + 1);
        }
        SourceLocation paren = parenAfter(callee);
        if (paren.isInvalid()) {
            stopAt(sm, at, "indirect call whose parenthesis cannot be located");
            return true;
        }
        if (types.empty())
            types = "void";
        callPrototypes[name] = "static inline " + retType + " " + name + "(" + params + ")\n{\n"
            "    typedef " + retType + " (*Target)(" + types + ");\n"
            "    " + (retType == "void" ? "" : "return ") + "((Target)pc_resolve_call(fn, \"" +
            name.substr(8) + "\"))(" + args + ");\n}\n";
        wrapExpr(callee, 0, name + "(", "");
        replace(paren, paren, call->getNumArgs() ? ", " : "");
        return true;
    }

    SourceLocation parenAfter(const Expr *callee) {
        Plumbing::Res r = pl.resolve(callee->getEndLoc());
        if (!r.body) {
            auto next = Lexer::findNextToken(r.loc, sm, pl.lo);
            return next && next->is(tok::l_paren) ? next->getLocation() : SourceLocation();
        }
        SourceLocation next = r.loc.getLocWithOffset(1);
        if (sm.getFileID(next) != sm.getFileID(r.loc))
            return SourceLocation();
        SourceLocation sp = sm.getSpellingLoc(next);
        return sp.isFileID() && *sm.getCharacterData(sp) == '(' ? next : SourceLocation();
    }

    bool VisitCStyleCastExpr(CStyleCastExpr *c) {
        TypeSourceInfo *tsi = c->getTypeInfoAsWritten();
        QualType t = c->getTypeAsWritten();
        rewriteType(tsi->getTypeLoc(), t, false);
        return true;
    }

    void rewriteType(TypeLoc tl, QualType t, bool mem) {
        QualType n = mapT(t, mem, true);
        if (ctx.hasSameType(n, t))
            return;
        std::string text = typeText(n);
        if (unnameable(text)) {
            stopAt(sm, tl.getBeginLoc(), "type without a name");
            return;
        }
        SourceLocation b = tl.getBeginLoc();
        Mapped m;
        if (!ready(b, tl.getEndLoc(), m))
            return;
        if (m.body) {
            pl.add(m, {0, 0, 0, 1, 0, text, ""}, b);
            return;
        }
        unsigned start = backOver(m.fid, m.b);
        m.b = start;
        pl.add(m, {0, 0, 0, 1, 0, text, ""}, b);
    }

    unsigned backOver(FileID fid, unsigned off) {
        llvm::StringRef buf = sm.getBufferData(fid);
        while (true) {
            unsigned p = off;
            while (p > 0 && isspace((unsigned char)buf[p - 1]))
                --p;
            unsigned q = p;
            while (q > 0 && (isalnum((unsigned char)buf[q - 1]) || buf[q - 1] == '_'))
                --q;
            llvm::StringRef word = buf.substr(q, p - q);
            if (q < p && (word == "const" || word == "volatile" || word == "restrict" || word == "__restrict" ||
                          word == "__const"))
                off = q;
            else
                return off;
        }
    }

    bool VisitUnaryExprOrTypeTraitExpr(UnaryExprOrTypeTraitExpr *e) {
        if (e->getKind() != UETT_SizeOf && e->getKind() != UETT_AlignOf && e->getKind() != UETT_PreferredAlignOf)
            return true;
        QualType t = e->isArgumentType() ? e->getArgumentType() : e->getArgumentExpr()->getType();
        if (t->isPointerType()) {
            replace(e->getBeginLoc(), e->getEndLoc(), "4");
            return true;
        }
        if (e->isArgumentType())
            rewriteType(e->getArgumentTypeInfo()->getTypeLoc(), t, true);
        return true;
    }

    bool VisitIntegerLiteral(IntegerLiteral *l) {
        SourceLocation loc = l->getBeginLoc();
        Plumbing::Res r = pl.resolve(loc);
        SourceLocation sp = sm.getSpellingLoc(r.body ? r.loc : loc);
        if (!sp.isFileID())
            return true;
        FileID f = sm.getFileID(sp);
        llvm::StringRef buf = sm.getBufferData(f);
        unsigned off = sm.getFileOffset(sp);
        unsigned len = Lexer::MeasureTokenLength(sp, sm, pl.lo);
        llvm::StringRef tok = buf.substr(off, len);
        size_t i = tok.size();
        while (i > 0 && (tok[i - 1] == 'l' || tok[i - 1] == 'L' || tok[i - 1] == 'u' || tok[i - 1] == 'U'))
            --i;
        llvm::StringRef suffix = tok.substr(i);
        if (suffix.empty() || suffix.lower().find("ll") != std::string::npos || suffix.lower().find('l') == std::string::npos)
            return true;
        replace(loc, l->getEndLoc(), tok.substr(0, i).str());
        return true;
    }

    bool VisitTypeLoc(TypeLoc tl) {
        auto bt = tl.getAs<BuiltinTypeLoc>();
        if (!bt)
            return true;
        BuiltinType::Kind k = bt.getTypePtr()->getKind();
        if (k != BuiltinType::Long && k != BuiltinType::ULong)
            return true;
        SourceLocation loc = bt.getBuiltinLoc();
        Mapped m;
        if (!ready(loc, loc, m))
            return true;
        FileID f = m.fid;
        llvm::StringRef buf = sm.getBufferData(f);
        auto isWord = [&](llvm::StringRef w) {
            return w == "long" || w == "int" || w == "unsigned" || w == "signed";
        };
        unsigned b = m.b, e = m.e;
        while (true) {
            unsigned p = b;
            while (p > 0 && isspace((unsigned char)buf[p - 1]))
                --p;
            unsigned q = p;
            while (q > 0 && (isalnum((unsigned char)buf[q - 1]) || buf[q - 1] == '_'))
                --q;
            if (q < p && isWord(buf.substr(q, p - q)))
                b = q;
            else
                break;
        }
        while (true) {
            unsigned p = e;
            while (p < buf.size() && isspace((unsigned char)buf[p]))
                ++p;
            unsigned q = p;
            while (q < buf.size() && (isalnum((unsigned char)buf[q]) || buf[q] == '_'))
                ++q;
            if (q > p && isWord(buf.substr(p, q - p)))
                e = q;
            else
                break;
        }
        m.b = b;
        m.e = e;
        pl.add(m, {0, 0, 0, 1, 0, k == BuiltinType::Long ? "int" : "unsigned int", ""}, loc);
        return true;
    }

    bool VisitVarDecl(VarDecl *v) {
        if (!isa<ParmVarDecl>(v))
            decls.push_back(v);
        if (dropsInit(v)) {
            dropped.insert(v->getInit());
            return true;
        }
        if (portDefinition(v)) {
            if (v->getType()->isIncompleteType())
                stopAt(sm, v->getLocation(), "port data with incomplete type");
            else
                portData[v->getName().str()] = std::to_string(*portVar(v)) + "\t" +
                                               std::to_string(ctx.getTypeSizeInChars(v->getType()).getQuantity());
        }
        if (v->hasInit() && v->getType()->isPointerType() && !isa<InitListExpr>(v->getInit()) && storedVar(v) &&
            !isa<ParmVarDecl>(v))
            useAs(v->getInit(), Raw);
        return true;
    }

    bool VisitFieldDecl(FieldDecl *f) {
        decls.push_back(f);
        return true;
    }

    bool VisitTagDecl(TagDecl *t) {
        if (t->isThisDeclarationADefinition())
            tags.push_back(t);
        return true;
    }

    std::set<const InitListExpr *> visitedLists;

    bool VisitInitListExpr(InitListExpr *ile) {
        if (auto *semantic = ile->getSemanticForm())
            ile = semantic;
        if (!visitedLists.insert(ile).second)
            return true;
        QualType t = ile->getType();
        if (const ArrayType *at = ctx.getAsArrayType(t)) {
            if (at->getElementType()->isPointerType())
                for (unsigned i = 0; i < ile->getNumInits(); ++i)
                    if (!isa<ImplicitValueInitExpr>(ile->getInit(i)))
                        useAs(ile->getInit(i), Raw);
            return true;
        }
        if (const RecordDecl *rd = t->getAsRecordDecl()) {
            if (rd->isUnion()) {
                if (const FieldDecl *f = ile->getInitializedFieldInUnion())
                    if (f->getType()->isPointerType() && ile->getNumInits() > 0 &&
                        !isa<ImplicitValueInitExpr>(ile->getInit(0)))
                        useAs(ile->getInit(0), Raw);
                return true;
            }
            unsigned i = 0;
            for (const FieldDecl *f : rd->fields()) {
                if (f->isUnnamedBitField())
                    continue;
                if (i >= ile->getNumInits())
                    break;
                if (f->getType()->isPointerType() && !isa<ImplicitValueInitExpr>(ile->getInit(i)))
                    useAs(ile->getInit(i), Raw);
                ++i;
            }
        }
        return true;
    }

    bool VisitFunctionDecl(FunctionDecl *fd) {
        // Keep signatures in the same encoding as indirect calls, before rewriting types.
        if (options.signatures && fd->doesThisDeclarationHaveABody()) {
            std::string name = fd->getNameAsString();
            std::optional<uint32_t> addr;
            if (!tables.empty())
                addr = lookupIn(tables.front(), name);
            if (!addr)
                addr = portAddress(name);
            if (addr) {
                const auto *proto = fd->getType()->getAs<FunctionProtoType>();
                std::string type, signature;
                if (proto && !proto->isVariadic()) {
                    signature = callCode(ctx, proto->getReturnType(), type);
                    for (auto param : proto->param_types()) {
                        // A transparent union uses its first member's ABI for arguments only.
                        // Record the word passed by value without changing the C declaration.
                        if (param->isUnionType()) {
                            auto *record = param->getAsRecordDecl()->getDefinition();
                            if (record && record->hasAttr<TransparentUnionAttr>() && !record->field_empty() &&
                                ctx.getTypeSize(param) == 32) {
                                QualType first = (*record->field_begin())->getType();
                                if (first->isIntegerType() && ctx.getTypeSize(first) == 32)
                                    param = first;
                            }
                        }
                        std::string code = callCode(ctx, param, type);
                        if (signature.empty() || code.empty()) {
                            signature.clear();
                            break;
                        }
                        signature += "_" + code;
                    }
                }
                definitions[name] = std::to_string(*addr) + "\t" + signature;
            }
        }
        QualType ret = fd->getReturnType();
        QualType n = mapT(ret, false, false);
        if (ctx.hasSameType(n, ret))
            return true;
        if (isFnPtr(ret) && !isa<TypedefType>(ret.getTypePtr())) {
            stopAt(sm, fd->getLocation(), "function returning a function pointer");
            return true;
        }
        SourceRange r = fd->getReturnTypeSourceRange();
        if (r.isInvalid()) {
            stopAt(sm, fd->getLocation(), "return type without a source range");
            return true;
        }
        std::string text = typeText(mapT(ret, false, true));
        if (unnameable(text)) {
            stopAt(sm, fd->getLocation(), "return type without a name");
            return true;
        }
        replaceBack(r.getBegin(), r.getEnd(), text);
        return true;
    }

    void replaceBack(SourceLocation b, SourceLocation e, const std::string &text) {
        Mapped m;
        if (!ready(b, e, m))
            return;
        if (m.body) {
            stopAt(sm, b, "declaration inside a macro");
            return;
        }
        m.b = backOver(m.fid, m.b);
        pl.add(m, {0, 0, 0, 1, 0, text, ""}, b);
    }

    bool VisitParmVarDecl(ParmVarDecl *p) {
        QualType t = p->getType();
        bool mem = taken.count(p) != 0;
        QualType n = mapT(t, mem, false);
        if (ctx.hasSameType(n, t))
            return true;
        if (mem) {
            stopAt(sm, p->getLocation(), "parameter whose address is taken");
            return true;
        }
        std::string name = p->getIdentifier() ? p->getName().str() : "";
        std::string text = typeText(mapT(t, false, true), name);
        if (unnameable(text)) {
            stopAt(sm, p->getLocation(), "parameter type without a name");
            return true;
        }
        SourceLocation endTok;
        if (name.empty())
            endTok = p->getTypeSourceInfo()->getTypeLoc().getEndLoc();
        else if (!declaratorEnd(p->getBeginLoc(), p->getLocation(), endTok))
            return true;
        replaceBack(p->getBeginLoc(), endTok, text);
        return true;
    }

    bool declaratorEnd(SourceLocation from, SourceLocation name, SourceLocation &endTok, std::string *tail = nullptr) {
        // Only the declarator needs the alias token. Keep expression edits on the macro body.
        if (name.isMacroID()) {
            auto use = sm.getImmediateExpansionRange(name).getBegin();
            if (use.isFileID() && pl.identifierAliases.count(use.getRawEncoding()))
                name = use;
        }
        if (from.isMacroID() || name.isMacroID()) {
            stopAt(sm, name, "declaration inside a macro");
            return false;
        }
        int open = 0;
        SourceLocation cur = from;
        Token tok;
        if (Lexer::getRawToken(cur, tok, sm, pl.lo, true)) {
            stopAt(sm, from, "cannot read declaration");
            return false;
        }
        for (unsigned guard = 0; guard < 4096; ++guard) {
            if (tok.getLocation() == name)
                break;
            if (tok.is(tok::l_paren))
                ++open;
            else if (tok.is(tok::r_paren))
                --open;
            else if (tok.is(tok::raw_identifier)) {
                llvm::StringRef w = tok.getRawIdentifier();
                if (w == "__attribute__" || w == "__asm__" || w == "asm" || w == "_Alignas" || w == "__declspec" ||
                    w == "__typeof__" || w == "typeof") {
                    stopAt(sm, from, "declaration with attributes or typeof");
                    return false;
                }
            } else if (tok.is(tok::l_brace)) {
                stopAt(sm, from, "type defined inside the declaration");
                return false;
            }
            auto next = Lexer::findNextToken(tok.getLocation(), sm, pl.lo);
            if (!next) {
                stopAt(sm, from, "cannot read declaration");
                return false;
            }
            tok = *next;
        }
        int depth = 0;
        SourceLocation lastTok = name;
        while (true) {
            auto next = Lexer::findNextToken(lastTok, sm, pl.lo);
            if (!next) {
                stopAt(sm, name, "cannot read declarator");
                return false;
            }
            const Token &t = *next;
            if (t.isOneOf(tok::l_paren, tok::l_square)) {
                ++depth;
            } else if (t.is(tok::r_square)) {
                --depth;
            } else if (t.is(tok::r_paren)) {
                if (depth > 0)
                    --depth;
                else if (open > 0)
                    --open;
                else
                    break;
            } else if (depth == 0 && t.isOneOf(tok::comma, tok::semi, tok::equal, tok::colon, tok::l_brace)) {
                break;
            } else if (depth == 0 && tail && t.is(tok::raw_identifier) && (t.getRawIdentifier() == "SECTION" || t.getRawIdentifier() == "__attribute__")) {
                auto open = Lexer::findNextToken(t.getLocation(), sm, pl.lo);
                if (!open || !open->is(tok::l_paren)) {
                    stopAt(sm, name, "unexpected token in declarator");
                    return false;
                }
                SourceLocation cur = open->getLocation();
                int parens = 1;
                while (parens) {
                    auto next = Lexer::findNextToken(cur, sm, pl.lo);
                    if (!next) {
                        stopAt(sm, name, "cannot read declarator");
                        return false;
                    }
                    parens += next->is(tok::l_paren) - next->is(tok::r_paren);
                    cur = next->getLocation();
                }
                unsigned len = Lexer::MeasureTokenLength(cur, sm, pl.lo);
                *tail += " " + std::string(sm.getBufferData(sm.getFileID(t.getLocation()))
                                               .substr(sm.getFileOffset(t.getLocation()),
                                                       sm.getFileOffset(cur) + len - sm.getFileOffset(t.getLocation())));
                lastTok = cur;
                continue;
            } else if (depth == 0) {
                stopAt(sm, name, "unexpected token in declarator");
                return false;
            }
            lastTok = t.getLocation();
        }
        endTok = lastTok;
        return true;
    }

    void emitGroups() {
        std::map<unsigned, std::vector<const DeclaratorDecl *>> groups;
        for (const DeclaratorDecl *d : decls) {
            if (d->getBeginLoc().isInvalid() || d->getLocation().isInvalid())
                continue;
            if (const auto *v = dyn_cast<VarDecl>(d))
                if (v->isImplicit())
                    continue;
            groups[d->getBeginLoc().getRawEncoding()].push_back(d);
        }
        for (auto &[key, list] : groups) {
            std::sort(list.begin(), list.end(), [&](auto *a, auto *b) {
                return sm.isBeforeInTranslationUnit(a->getLocation(), b->getLocation());
            });
            list.erase(std::unique(list.begin(), list.end(), [](auto *a, auto *b) {
                return a->getLocation() == b->getLocation();
            }), list.end());
            bool any = false;
            std::vector<QualType> news;
            for (const DeclaratorDecl *d : list) {
                QualType t = d->getType(), n = declType(d, false);
                news.push_back(declType(d, true));
                if (!ctx.hasSameType(n, t))
                    any = true;
                if (const auto *v = dyn_cast<VarDecl>(d))
                    if (rewritesDefinition(v))
                        any = true;
            }
            if (!any)
                continue;
            emitGroup(list, news);
        }
    }

    QualType declType(const DeclaratorDecl *d, bool longs) {
        QualType t = d->getType();
        if (isa<FieldDecl>(d))
            return mapT(t, true, longs);
        const VarDecl *v = cast<VarDecl>(d);
        return mapT(t, storedVar(v), longs);
    }

    void emitGroup(const std::vector<const DeclaratorDecl *> &list, const std::vector<QualType> &news) {
        const DeclaratorDecl *firstD = list[0];
        SourceLocation start = firstD->getBeginLoc();
        // Preserve the inline record definition. Its fields have independent edits.
        if (const auto *v = dyn_cast<VarDecl>(firstD); v && list.size() == 1 && dropsInit(v) &&
            v->getStorageClass() == SC_Static && v->getType()->isRecordType() &&
            !v->getType()->getAsRecordDecl()->getIdentifier() && ctx.hasSameType(v->getType(), news[0])) {
            auto eq = Lexer::findNextToken(v->getLocation(), sm, pl.lo);
            auto end = v->getInit()->getEndLoc();
            if (eq && eq->is(tok::equal) && end.isFileID() && sm.getFileID(eq->getLocation()) == sm.getFileID(end)) {
                replace(eq->getLocation(), end, "");
                return;
            }
        }
        for (const TagDecl *t : tags)
            if (t->getBeginLoc().isValid() && !sm.isBeforeInTranslationUnit(t->getBeginLoc(), start) &&
                sm.isBeforeInTranslationUnit(t->getEndLoc(), firstD->getLocation())) {
                stopAt(sm, start, "type defined inside the declaration");
                return;
            }
        std::string storage;
        std::string portName;
        for (const DeclaratorDecl *d : list)
            if (const auto *v = dyn_cast<VarDecl>(d); v && portDefinition(v)) {
                if (list.size() > 1) {
                    stopAt(sm, start, "port data declared with other variables");
                    return;
                }
                char buf[16];
                snprintf(buf, sizeof buf, "%08X", *portVar(v));
                portName = std::string("pc_port_init_") + buf;
            }
        if (const auto *v = dyn_cast<VarDecl>(firstD)) {
            switch (v->getStorageClass()) {
            case SC_Static: storage = "static "; break;
            case SC_Extern: storage = "extern "; break;
            case SC_Register: storage = "register "; break;
            default: break;
            }
            if (rewritesDefinition(v) && v->getStorageClass() == SC_None)
                storage = "extern ";
            if (!portName.empty())
                storage.clear();
        }
        SourceLocation prevEnd;
        for (size_t i = 0; i < list.size(); ++i) {
            const DeclaratorDecl *d = list[i];
            std::string name = d->getName().str();
            std::string text = typeText(news[i], name);
            if (unnameable(text)) {
                stopAt(sm, d->getLocation(), "type without a name");
                return;
            }
            SourceLocation endTok;
            SourceLocation from = i == 0 ? start : prevEnd;
            std::string tail;
            if (!declaratorEnd(from, d->getLocation(), endTok, &tail))
                return;
            text += tail;
            if (!portName.empty()) {
                std::string init = typeText(news[i], portName);
                if (unnameable(init)) {
                    stopAt(sm, d->getLocation(), "type without a name");
                    return;
                }
                text = "extern " + text + "; " + init + tail;
            }
            SourceLocation after = endTok;
            const auto *dv = dyn_cast<VarDecl>(d);
            if (dv && dv->hasInit()) {
                SourceRange er = sm.getExpansionRange(dv->getInit()->getEndLoc()).getAsRange();
                after = er.getEnd();
            }
            if (dv && dropsInit(dv))
                endTok = after;
            Mapped m;
            if (i == 0) {
                if (!ready(start, endTok, m))
                    return;
                if (m.body) {
                    stopAt(sm, start, "declaration inside a macro");
                    return;
                }
                pl.add(m, {0, 0, 0, 1, 0, storage + text, ""}, start);
            } else {
                if (!ready(prevEnd, endTok, m))
                    return;
                pl.add(m, {0, 0, 0, 1, 0, "; " + storage + text, ""}, prevEnd);
            }
            // The new declaration spells the actual name, so this alias use no longer
            // participates in the consistency check for edits to the macro body.
            if (d->getLocation().isMacroID()) {
                unsigned use = sm.getImmediateExpansionRange(d->getLocation()).getBegin().getRawEncoding();
                auto alias = pl.identifierAliases.find(use);
                if (alias != pl.identifierAliases.end())
                    pl.expansions[alias->second].erase(use);
            }
            if (i + 1 < list.size()) {
                SourceLocation cur = after;
                while (true) {
                    auto next = Lexer::findNextToken(cur, sm, pl.lo);
                    if (!next) {
                        stopAt(sm, cur, "cannot find the end of the declarator");
                        return;
                    }
                    if (next->is(tok::comma)) {
                        prevEnd = next->getLocation();
                        break;
                    }
                    if (next->isOneOf(tok::semi, tok::eof)) {
                        stopAt(sm, cur, "cannot find the next declarator");
                        return;
                    }
                    cur = next->getLocation();
                }
            }
        }
    }
};

class Consumer : public ASTConsumer {
public:
    explicit Consumer(CompilerInstance &ci) : ci(ci) {}

    void HandleTranslationUnit(ASTContext &ctx) override {
        SourceManager &sm = ci.getSourceManager();
        Visitor imp(ctx, *pl, collectTaken(ctx));
        implicitStops(imp, ctx);
        imp.TraverseDecl(ctx.getTranslationUnitDecl());
        imp.emitGroups();
        pl->finish();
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
            outputs[rel] = pl->apply(fid, sm.getBufferData(fid));
        }
    }

    void attach(Plumbing *p) { pl = p; }

private:
    static std::set<const VarDecl *> collectTaken(ASTContext &ctx) {
        AddrVisitor av;
        av.TraverseDecl(ctx.getTranslationUnitDecl());
        return av.taken;
    }

    class Implicit : public RecursiveASTVisitor<Implicit> {
    public:
        explicit Implicit(SourceManager &sm) : sm(sm) {}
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
            stops.insert({rel, p.getLine(), p.getColumn(), "implicit declaration of '" + fn->getNameAsString() + "'"});
            return true;
        }
        SourceManager &sm;
    };

    void implicitStops(Visitor &, ASTContext &ctx) {
        Implicit(ctx.getSourceManager()).TraverseDecl(ctx.getTranslationUnitDecl());
    }

    CompilerInstance &ci;
    Plumbing *pl = nullptr;
};

class Action : public ASTFrontendAction {
public:
    std::unique_ptr<ASTConsumer> CreateASTConsumer(CompilerInstance &ci, llvm::StringRef) override {
        plumbing = std::make_unique<Plumbing>(ci.getSourceManager(), ci.getLangOpts());
        ci.getPreprocessor().addPPCallbacks(std::make_unique<PP>(*plumbing));
        auto consumer = std::make_unique<Consumer>(ci);
        consumer->attach(plumbing.get());
        return consumer;
    }

    void EndSourceFileAction() override { plumbing.reset(); }

private:
    std::unique_ptr<Plumbing> plumbing;
};

} // namespace

int instrumentInterrupts(const char *input, const char *output);

int main(int argc, char **argv) {
    if (argc == 4 && std::string(argv[1]) == "--interrupts")
        return instrumentInterrupts(argv[2], argv[3]);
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
        else if (a == "--object")
            options.object = value();
        else if (a == "--signatures")
            options.signatures = true;
        else if (a == "--keep-output")
            options.keepOutput = true;
        else if (a == "--port-symbols")
            options.portSymbols = value();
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
        llvm::errs() << "usage: addr32 --root DIR --out DIR --image NAME [--object NAME] [--keep-output] [--signatures] [--symbols TSV]... [--port-symbols TSV] -- CLANG-ARGS SOURCE\n";
        return 2;
    }
    unitStem = llvm::sys::path::stem(options.object).str();
    for (const std::string &path : options.symbols)
        if (!loadSymbols(path)) {
            llvm::errs() << "addr32: cannot read " << path << "\n";
            return 2;
        }
    if (!options.portSymbols.empty() && !loadSymbols(options.portSymbols, true)) {
        llvm::errs() << "addr32: cannot read " << options.portSymbols << "\n";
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

    for (const auto &[file, line, col, reason] : stops)
        llvm::errs() << file << ":" << line << ":" << col << ": addr32: " << reason << "\n";
    if (!stops.empty() && !options.keepOutput)
        return 1;

    std::string header = "#ifndef PC_CALLS_H\n#define PC_CALLS_H\n\n#include <stdint.h>\n\n";
    if (!callPrototypes.empty())
        header += "#include \"pc/thunks.h\"\n\n";
    for (const auto &[name, text] : callPrototypes)
        header += text;
    header += "\n#endif\n";
    outputs["pc_calls.h"] = header;
    if (options.signatures) {
        std::string text;
        for (const auto &[name, entry] : definitions)
            text += name + "\t" + entry + "\n";
        outputs["signatures.tsv"] = text;
        std::string data;
        for (const auto &[name, entry] : portData)
            data += name + "\t" + entry + "\n";
        outputs["port_data.tsv"] = data;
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
    return stops.empty() ? 0 : 1;
}
