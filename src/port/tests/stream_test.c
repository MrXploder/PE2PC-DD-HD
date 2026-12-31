#include "cdstream.c"
#include "cdaudio.c"
#include "gamemain.c"

enum { VBLANK_SIGNAL = 10, READ_SIGNAL = 12 };
extern void (*signal(int, void (*)(int)))(int);
extern _Noreturn void _exit(int);

_Static_assert(sizeof(_CdReadyEntry) == 20, "entry size");
_Static_assert(__builtin_offsetof(_CdReadyEntry, sector) == 4, "sector");
_Static_assert(__builtin_offsetof(_CdReadyEntry, pollFn) == 8, "poll");
_Static_assert(__builtin_offsetof(_CdReadyEntry, doneFn) == 12, "done");
_Static_assert(__builtin_offsetof(_CdReadyEntry, cancelFn) == 16, "cancel");

void unexpected_call(void)
{
    _exit(2);
}

#define CHECK(condition) do { if (!(condition)) unexpected_call(); } while (0)

static s32 pollJob(_CdReadyEntry* entry)
{
    CHECK(entry == &_gCdReadyQueue.entries[_gCdReadyQueue.readIdx]);
    CHECK(entry->active && entry->firstPoll == (entry->phase == 0));
    entry->firstPoll = 0;
    s32 result = ++entry->phase == 2 ? -1 : 0;
    printf("pollFn %d %d\n", entry->sector, result);
    return result;
}

static void doneJob(void)
{
    _CdReadyEntry* entry = &_gCdReadyQueue.entries[_gCdReadyQueue.readIdx];
    CHECK(entry->active && entry->phase == 2);
    printf("doneFn %d\n", entry->sector);
}

static void cancelJob(_CdReadyEntry* entry)
{
    CHECK(entry == &_gCdReadyQueue.entries[_gCdReadyQueue.readIdx]);
    CHECK(entry->cancelled && !entry->active && !entry->firstPoll);
    entry->cancelPending = ++entry->phase == 2;
    printf("cancelFn %d %d\n", entry->sector, entry->cancelPending);
}

static void enqueue(int sector, void (*done)(void), void (*cancel)(_CdReadyEntry*))
{
    const u32 words[5] = { 0, sector, (u32)pollJob, (u32)done, (u32)cancel };
    _CdReadyEntry job;
    __builtin_memcpy(&job, words, sizeof(words));
    CHECK(_cdReadyEnqueue(&job) != 0);
}

static void queueTest(void)
{
    enqueue(10, doneJob, cancelJob);
    enqueue(20, doneJob, cancelJob);
    enqueue(30, doneJob, cancelJob);
    _cdReadyCancel(3);
    _cdReadyPoll();
    CHECK(_gCdReadyQueue.readIdx == 0);
    _cdReadyPoll();
    CHECK(_gCdReadyQueue.readIdx == 1);
    _cdReadyPoll();
    _cdReadyCancel(2);
    _cdReadyPoll();
    CHECK(_gCdReadyQueue.readIdx == 1);
    _cdReadyPoll();
    CHECK(_gCdReadyQueue.readIdx == 2);
    _cdReadyPoll();
    CHECK(_gCdReadyQueue.readIdx == 3);
    enqueue(40, NULL, NULL);
    enqueue(50, NULL, NULL);
    _cdReadyPoll();
    _cdReadyPoll();
    CHECK(_gCdReadyQueue.readIdx == 0);
    _cdReadyPoll();
    _cdReadyCancel(1);
    _cdReadyPoll();
    CHECK(_gCdReadyQueue.readIdx == _gCdReadyQueue.writeIdx);
    puts("empty");
}

static void report(char event)
{
    char record[] = { event, ' ', '0' + gCdAudioProgress.stopStep, '\n' };
    CHECK(write(1, record, sizeof(record)) == sizeof(record));
}

static void inject(int event)
{
    if (!gCdAudioProgress.cancelRequested || (_gCdAudioState.playback.volume && !gCdAudioProgress.stopStep)) {
        report('P');
        return;
    }
    if (event == VBLANK_SIGNAL) {
        _displayVSyncCallback();
        report('V');
    } else {
        CHECK(event == READ_SIGNAL);
        _cdAudioStreamOpeningDoneCallback(1);
        report('R');
    }
}

void SetDispMask(int mask)
{
    CHECK(mask == 0);
    report('S');
}

int ResetCallback(void)
{
    CHECK(gCdAudioProgress.cancelRequested && gCdAudioProgress.stopStep == CD_AUDIO_STOP_STEP_DONE);
    if (_gCdAudioState.playback.volume) {
        CHECK(gDisplayState.vsyncCount == 34 && _gCdStreamRuntime.channels.voiceAttr[0].volume.left == 0);
    }
    CHECK(!cdStreamIsBusy());
    report('C');
    _exit(0);
}

int VSync(int mode) { CHECK(mode == 1); return 0; }
void padPollPort0(void) {}
void spuTickVoices(void) {}
void sndEvtDrainQueue(void) {}
void spuFlushVoiceUpdates(void) {}
void spuKeyOff(u32 voice) { CHECK(voice < 2); }
long SpuSetIRQ(long mode) { CHECK(mode == SPU_OFF); return 0; }
SpuIRQCallbackProc SpuSetIRQCallback(SpuIRQCallbackProc callback) { CHECK(!callback); return NULL; }

int main(int argc, char** argv)
{
    CHECK(argc == 2);
    char scenario = argv[1][0];
    if (scenario == 'q') {
        queueTest();
        return 0;
    }
    signal(VBLANK_SIGNAL, inject);
    signal(READ_SIGNAL, inject);
    gDisplayPendingFlip = -1;
    _gCdAudioState.playback.baseSector = 100;
    if (scenario == 'i') {
        gCdAudioProgress.stopStep = CD_AUDIO_STOP_STEP_DONE;
    } else if (scenario == 'c') {
        gCdAudioProgress.playStep = CD_AUDIO_PLAY_STEP_DONE;
    } else if (scenario == 'r') {
        gCdAudioProgress.playStep = CD_AUDIO_PLAY_STEP_START;
        gCdAudioProgress.openStep = CD_AUDIO_OPEN_STEP_WAIT_READ;
        _gCdAudioState.playback.driver = CD_AUDIO_DRIVER_PLAY;
    } else {
        CHECK(scenario == 'f');
        gCdAudioProgress.playStep = CD_AUDIO_PLAY_STEP_WAIT_END;
        gCdAudioProgress.openStep = CD_AUDIO_OPEN_STEP_DONE;
        _gCdAudioState.playback.driver = CD_AUDIO_DRIVER_STOP;
        _gCdAudioState.playback.volume = 64 << CD_AUDIO_VOLUME_LEVEL_SHIFT;
        _gCdStreamRuntime.state.flags0 = CD_STREAM_ACTIVE | CD_STREAM_VOICES_ON;
        _gCdStreamRuntime.state.voiceR = 1;
    }
    _gameMainInitialize();
    return 1;
}
