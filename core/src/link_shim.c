// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT
//
// The part of the Mac app link that needs C: libxpc's block-based API and the
// Security framework. No decisions about tasks are made here; see link.rs.
//
// Wire format: an XPC dictionary with one data value, "json", each way.

#include <CommonCrypto/CommonDigest.h>
#include <CoreFoundation/CoreFoundation.h>
#include <Security/Security.h>
#include <dispatch/dispatch.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <xpc/xpc.h>

#define MAX_REQUEST_BYTES (64 * 1024)

// Answers one message by calling friday_link_reply(ctx, ...) before returning.
typedef void (*friday_link_handler)(const uint8_t *json, size_t len, void *ctx);

void friday_link_reply(void *ctx, const uint8_t *json, size_t len) {
    xpc_dictionary_set_data((xpc_object_t)ctx, "json", json, len);
}

static void on_message(xpc_connection_t peer, xpc_object_t message, friday_link_handler handler) {
    // libxpc has already checked the sender's code signature for this message.
    if (xpc_get_type(message) != XPC_TYPE_DICTIONARY) return;
    size_t len = 0;
    const void *json = xpc_dictionary_get_data(message, "json", &len);
    xpc_object_t reply = xpc_dictionary_create_reply(message);
    if (reply == NULL) return;
    if (json == NULL || len > MAX_REQUEST_BYTES) {
        xpc_release(reply);
        xpc_connection_cancel(peer);
        return;
    }
    handler(json, len, reply);
    xpc_connection_send_message(peer, reply);
    xpc_release(reply);
}

static xpc_connection_t start_listener(xpc_connection_t listener, const char *requirement,
                                       friday_link_handler handler, dispatch_queue_t queue) {
    char *rule = strdup(requirement);
    xpc_connection_set_event_handler(listener, ^(xpc_object_t event) {
        if (xpc_get_type(event) != XPC_TYPE_CONNECTION) return;
        xpc_connection_t peer = (xpc_connection_t)event;
        // Same user, and signed as the Friday app by whoever signed Core.
        // Set before activation, so nothing is read from an unchecked caller.
        int refused = xpc_connection_get_euid(peer) != geteuid() ||
                      xpc_connection_set_peer_code_signing_requirement(peer, rule) != 0;
        xpc_connection_set_target_queue(peer, queue);
        xpc_connection_set_event_handler(peer, ^(xpc_object_t message) {
            if (!refused) on_message(peer, message, handler);
        });
        xpc_connection_activate(peer);
        if (refused) xpc_connection_cancel(peer);
    });
    xpc_connection_activate(listener);
    return listener;
}

// Listens on a Mach service that launchd declared for this process. Never returns.
void friday_link_serve(const char *service, const char *requirement, friday_link_handler handler) {
    // Concurrent, so a slow question to the brain does not hold up the task list.
    // Each connection still gets its own messages in order.
    dispatch_queue_t queue =
        dispatch_queue_create("com.dhruvchawla.friday.core.link", DISPATCH_QUEUE_CONCURRENT);
    xpc_connection_t listener =
        xpc_connection_create_mach_service(service, queue, XPC_CONNECTION_MACH_SERVICE_LISTENER);
    start_listener(listener, requirement, handler, queue);
    dispatch_main();
}

// Writes the requirement clause "signed by the same signer as this process":
// the Team ID for Apple-issued certificates, otherwise the exact certificate.
// Returns 0, or -1 when this process has no signer (unsigned or ad hoc).
int friday_link_same_signer(char *out, size_t size) {
    int result = -1;
    SecCodeRef self = NULL;
    SecStaticCodeRef code = NULL;
    CFDictionaryRef info = NULL;
    if (SecCodeCopySelf(kSecCSDefaultFlags, &self) == errSecSuccess &&
        SecCodeCopyStaticCode(self, kSecCSDefaultFlags, &code) == errSecSuccess &&
        SecCodeCopySigningInformation(code, kSecCSSigningInformation, &info) == errSecSuccess) {
        CFStringRef team = CFDictionaryGetValue(info, kSecCodeInfoTeamIdentifier);
        CFArrayRef certs = CFDictionaryGetValue(info, kSecCodeInfoCertificates);
        char id[64];
        if (team != NULL && CFStringGetCString(team, id, sizeof id, kCFStringEncodingUTF8)) {
            snprintf(out, size, "anchor apple generic and certificate leaf[subject.OU] = \"%s\"", id);
            result = 0;
        } else if (certs != NULL && CFArrayGetCount(certs) > 0) {
            CFDataRef der = SecCertificateCopyData((SecCertificateRef)CFArrayGetValueAtIndex(certs, 0));
            // The requirement language names certificates by SHA-1.
            unsigned char sha[CC_SHA1_DIGEST_LENGTH];
            CC_SHA1(CFDataGetBytePtr(der), (CC_LONG)CFDataGetLength(der), sha);
            CFRelease(der);
            char hex[2 * CC_SHA1_DIGEST_LENGTH + 1];
            for (int i = 0; i < CC_SHA1_DIGEST_LENGTH; i++) snprintf(hex + 2 * i, 3, "%02x", sha[i]);
            snprintf(out, size, "certificate leaf = H\"%s\"", hex);
            result = 0;
        }
    }
    if (info) CFRelease(info);
    if (code) CFRelease(code);
    if (self) CFRelease(self);
    return result;
}

// For tests: one request over a real XPC connection to a listener inside this
// process, guarded by `requirement`. Copies the reply into `out` and returns
// its length, or -1 when the call was refused.
long friday_link_loopback(const char *requirement, friday_link_handler handler, const uint8_t *json,
                          size_t len, uint8_t *out, size_t size) {
    dispatch_queue_t queue = dispatch_queue_create("friday.link.test", NULL);
    xpc_connection_t listener = start_listener(xpc_connection_create(NULL, queue), requirement, handler, queue);
    xpc_endpoint_t endpoint = xpc_endpoint_create(listener);
    xpc_connection_t client = xpc_connection_create_from_endpoint(endpoint);
    xpc_connection_set_event_handler(client, ^(xpc_object_t event) {
        (void)event;
    });
    xpc_connection_activate(client);
    xpc_object_t message = xpc_dictionary_create(NULL, NULL, 0);
    xpc_dictionary_set_data(message, "json", json, len);

    __block long result = -1;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    dispatch_queue_t replies = dispatch_queue_create("friday.link.test.reply", NULL);
    xpc_connection_send_message_with_reply(client, message, replies, ^(xpc_object_t reply) {
        if (xpc_get_type(reply) == XPC_TYPE_DICTIONARY) {
            size_t n = 0;
            const void *data = xpc_dictionary_get_data(reply, "json", &n);
            if (data != NULL && n <= size) {
                memcpy(out, data, n);
                result = (long)n;
            }
        }
        dispatch_semaphore_signal(done);
    });
    // A refused caller must not get an answer; it may not get an error either.
    long timed_out = dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC));
    xpc_connection_cancel(client);
    xpc_connection_cancel(listener);
    return timed_out ? -1 : result;
}
