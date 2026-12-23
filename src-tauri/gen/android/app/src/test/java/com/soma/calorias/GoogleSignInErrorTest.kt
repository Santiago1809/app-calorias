package com.soma.calorias

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GoogleSignInErrorTest {
    @Test
    fun onlyTheReauthFailureCountsAsGoogleRejectingTheApp() {
        assertTrue(GoogleSignInPlugin.isRejectedByGoogle("[16] Account reauth failed."))
        assertFalse(GoogleSignInPlugin.isRejectedByGoogle("[16] Cancelled by user."))
        assertFalse(GoogleSignInPlugin.isRejectedByGoogle("activity is cancelled by the user."))
        assertFalse(GoogleSignInPlugin.isRejectedByGoogle(null))
    }
}
