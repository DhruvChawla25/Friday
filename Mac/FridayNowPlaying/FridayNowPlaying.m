// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

// macOS's own "Now Playing" (the Control Center media tile), read locally.
//
// Since macOS 15.4 MediaRemote only answers Apple-signed processes, so Friday
// does not call it itself: it runs the system's /usr/bin/perl, which loads
// this library and calls friday_now_playing(), which does one job, prints one
// line and exits. (Not a load-time constructor: dyld holds its loader lock
// then, and MediaRemote's replies never arrive.)
//
//   FRIDAY_NOW_PLAYING=get     → one JSON object (or {} when nothing plays)
//   FRIDAY_NOW_PLAYING=send:N  → MRMediaRemoteSendCommand(N), prints "ok"
//
// Titles are printed for Friday to show and are never saved. No network.

#import <Foundation/Foundation.h>
#import <dlfcn.h>

typedef void (*GetInfoFn)(dispatch_queue_t, void (^)(CFDictionaryRef));
typedef void (*GetClientFn)(dispatch_queue_t, void (^)(id));
typedef void (*GetIsPlayingFn)(dispatch_queue_t, void (^)(Boolean));
typedef CFStringRef (*ClientStringFn)(id);
typedef Boolean (*SendCommandFn)(int, CFDictionaryRef);

static void *mediaRemote(void) {
    return dlopen("/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote", RTLD_NOW);
}

static void emit(NSString *line) {
    printf("%s\n", line.UTF8String);
    fflush(stdout);
}

static NSString *jsonString(NSDictionary *object) {
    NSData *data = [NSJSONSerialization dataWithJSONObject:object options:0 error:nil];
    return data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"{}";
}

static void readNowPlaying(void *framework) {
    GetInfoFn getInfo = (GetInfoFn)dlsym(framework, "MRMediaRemoteGetNowPlayingInfo");
    GetClientFn getClient = (GetClientFn)dlsym(framework, "MRMediaRemoteGetNowPlayingClient");
    GetIsPlayingFn getIsPlaying = (GetIsPlayingFn)dlsym(framework, "MRMediaRemoteGetNowPlayingApplicationIsPlaying");
    ClientStringFn bundleOf = (ClientStringFn)dlsym(framework, "MRNowPlayingClientGetBundleIdentifier");
    ClientStringFn parentOf = (ClientStringFn)dlsym(framework, "MRNowPlayingClientGetParentAppBundleIdentifier");
    if (!getInfo) {
        emit(@"{}");
        return;
    }
    dispatch_queue_t queue = dispatch_queue_create("friday.nowplaying", DISPATCH_QUEUE_SERIAL);
    dispatch_group_t group = dispatch_group_create();
    NSMutableDictionary *out = [NSMutableDictionary dictionary];

    dispatch_group_enter(group);
    getInfo(queue, ^(CFDictionaryRef raw) {
        NSDictionary *info = (__bridge NSDictionary *)raw;
        NSDictionary *keys = @{
            @"kMRMediaRemoteNowPlayingInfoTitle" : @"title",
            @"kMRMediaRemoteNowPlayingInfoArtist" : @"artist",
            @"kMRMediaRemoteNowPlayingInfoAlbum" : @"album",
            @"kMRMediaRemoteNowPlayingInfoPlaybackRate" : @"rate",
            @"kMRMediaRemoteNowPlayingInfoDuration" : @"duration",
            @"kMRMediaRemoteNowPlayingInfoElapsedTime" : @"elapsed",
        };
        for (NSString *key in keys) {
            id value = info[key];
            if ([value isKindOfClass:NSString.class] || [value isKindOfClass:NSNumber.class]) out[keys[key]] = value;
        }
        dispatch_group_leave(group);
    });
    if (getClient && bundleOf) {
        dispatch_group_enter(group);
        getClient(queue, ^(id client) {
            if (client) {
                NSString *bundle = (__bridge NSString *)bundleOf(client);
                NSString *parent = parentOf ? (__bridge NSString *)parentOf(client) : nil;
                if (bundle.length) out[@"bundle"] = bundle;
                if (parent.length) out[@"parent"] = parent;
            }
            dispatch_group_leave(group);
        });
    }
    if (getIsPlaying) {
        dispatch_group_enter(group);
        getIsPlaying(queue, ^(Boolean playing) {
            out[@"playing"] = @(playing != 0);
            dispatch_group_leave(group);
        });
    }
    dispatch_group_wait(group, dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC));
    __block NSString *line;
    dispatch_sync(queue, ^{
        line = out[@"title"] ? jsonString(out) : @"{}";
    });
    emit(line);
}

static void sendCommand(void *framework, int command) {
    SendCommandFn send = (SendCommandFn)dlsym(framework, "MRMediaRemoteSendCommand");
    emit(send && send(command, NULL) ? @"ok" : @"failed");
}

/// Called by perl as an XSUB; perl's arguments are ignored.
__attribute__((visibility("default"))) void friday_now_playing(void) {
    const char *mode = getenv("FRIDAY_NOW_PLAYING");
    if (!mode) exit(1);
    @autoreleasepool {
        void *framework = mediaRemote();
        if (!framework) {
            emit(@"{}");
        } else if (strcmp(mode, "get") == 0) {
            readNowPlaying(framework);
        } else if (strncmp(mode, "send:", 5) == 0) {
            int command = atoi(mode + 5);
            // Only play, pause, toggle, next and previous.
            if (command == 0 || command == 1 || command == 2 || command == 4 || command == 5) {
                sendCommand(framework, command);
            } else {
                emit(@"failed");
            }
        }
    }
    exit(0);
}
