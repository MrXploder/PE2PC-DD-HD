#include <assert.h>
#include "main/cdaudio_types.h"
#include "main/sound_types.h"
#include "cdaudio.h"

enum {
    CD_AUDIO_DRIVER_IDLE = 0,
    CD_AUDIO_DRIVER_STOP = 2,
    CD_AUDIO_DRIVER_FADE_OUT = 3,
    CD_AUDIO_DRIVER_LOAD_WAVES = 6,
    CD_AUDIO_VOLUME_LEVEL_SHIFT = 7,
    CD_AUDIO_FADE_OUT_UPDATES = 32,
    LINEAR_INTERPOLATOR_UNITY_GAIN = 65535,
    LINEAR_INTERPOLATOR_DECREASING = -1,
    LINEAR_INTERPOLATOR_INCREASING = 1
};

static CdAudioProgress gCdAudioProgress;
static struct { int openPending; } _gCdAudioDriverStatus;
static struct {
    struct { int voiceL, voiceR; } streamParams;
    struct { int driver, volume; } playback;
    LinInterp ramp;
} _gCdAudioState;
static unsigned ticks, releases, stops;
static int volume;

void pilot_start_blanks(void);

static void cdStreamSetVolume(s16 value)
{
    assert(value >= 0 && value < volume);
    volume = value;
}

static void cdStreamStop(void)
{
    assert(volume == 0);
    stops++;
}

static void spuKeyOff(int voice)
{
    assert(voice == 0);
    releases++;
}

static int cdStreamIsBusy(void)
{
    return 0;
}

#include "pilot_audio.h"

unsigned pilot_blank(void)
{
    ticks++;
    int driver = _cdAudioStopDriver();
    assert((driver == CD_AUDIO_DRIVER_IDLE) == (ticks == 34));
    return gCdAudioProgress.stopStep;
}

unsigned pilot_reset(int playing)
{
    ticks = releases = stops = 0;
    gCdAudioProgress = (CdAudioProgress){0};
    gCdAudioProgress.playStep = playing ? CD_AUDIO_PLAY_STEP_WAIT_END : CD_AUDIO_PLAY_STEP_NONE;
    gCdAudioProgress.openStep = CD_AUDIO_OPEN_STEP_DONE;
    _gCdAudioState.playback.driver = playing ? CD_AUDIO_DRIVER_STOP : CD_AUDIO_DRIVER_IDLE;
    _gCdAudioState.playback.volume = volume = 64 << CD_AUDIO_VOLUME_LEVEL_SHIFT;
    gCdAudioProgress.stopStep = playing ? 0 : CD_AUDIO_STOP_STEP_DONE;
    if (playing)
        pilot_start_blanks();
    cdAudioCancelAndWait();
    assert(gCdAudioProgress.cancelRequested && stops == playing);
    assert(gCdAudioProgress.stopStep == CD_AUDIO_STOP_STEP_DONE);
    assert(releases == (playing ? 2 : 0));
    return ticks;
}

unsigned pilot_spin(unsigned* word, int mode)
{
    if (mode == 1) {
again:
        if (!*word)
            goto again;
    } else if (mode == 2) {
        while (!*word) {}
    }
    return *word;
}
